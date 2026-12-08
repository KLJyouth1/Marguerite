"""网关持久化：渠道、密钥、请求、用量、预扣、审计。"""
from __future__ import annotations

import json
from typing import Any

from app.errors import ApiError
from app.multitenant.util import new_id, now_ms

from .channel import ChannelConfig, ModelSpec, build_channel, channel_class
from .pricing import to_minor, wallet_micros
from .secrets import seal, vault_ready

# HARDCODED-CONSTANTS
# 网关日志/用量/审计列表的分页边界。
DEFAULT_LIST_LIMIT = 100
MAX_PAGE_SIZE = 500
MIN_PAGE_SIZE = 1
NON_NEGATIVE = 0


def _loads(value: str | None, default):
    try:
        return json.loads(value) if value else default
    except (TypeError, ValueError):
        return default


def channel_config(row: Any) -> ChannelConfig:
    models = tuple(ModelSpec.from_dict(item) for item in _loads(row["models_json"], []))
    return ChannelConfig(
        id=row["id"],
        name=row["name"],
        kind=row["kind"],
        provider=row["provider"],
        source_type=row["source_type"],
        base_url=row["base_url"],
        credential_kind=row["credential_kind"],
        credential_ref=row["credential_ref"],
        credential_secret=row["credential_secret"],
        authorization_ref=row["authorization_ref"],
        models=models,
        priority=int(row["priority"]),
        weight=int(row["weight"]),
        enabled=bool(row["enabled"]),
        health=_loads(row["health_json"], {}),
    )


def channel_view(row: Any) -> dict[str, Any]:
    config = channel_config(row)
    return {
        "id": config.id,
        "org_id": row["org_id"] if "org_id" in row.keys() else None,
        "name": config.name,
        "kind": config.kind,
        "provider": config.provider,
        "source_type": config.source_type,
        "base_url": config.base_url,
        "credential_kind": config.credential_kind,
        "credential_ref": config.credential_ref,
        "has_secret": bool(config.credential_secret),
        "authorization_ref": config.authorization_ref,
        "models": [model.to_dict() for model in config.models],
        "priority": config.priority,
        "weight": config.weight,
        "enabled": config.enabled,
        "health": config.health,
        "created_at_ms": row["created_at_ms"],
        "updated_at_ms": row["updated_at_ms"],
    }


def _build_from_input(data: dict[str, Any], existing: Any | None = None) -> ChannelConfig:
    kind = str(data.get("kind") or (existing["kind"] if existing else "")).strip()
    try:
        cls = channel_class(kind)
    except Exception as exc:  # ChannelError 统一转 422
        raise ApiError(422, "CHANNEL_KIND_UNKNOWN", str(exc)) from exc

    models_raw = data.get("models")
    if models_raw is None and existing is not None:
        models_raw = _loads(existing["models_json"], [])
    try:
        models = tuple(ModelSpec.from_dict(item) for item in (models_raw or []))
    except (KeyError, TypeError, ValueError) as exc:
        raise ApiError(422, "MODEL_SPEC_INVALID", f"模型声明非法：{exc}") from exc
    # 只在管理员写入时拒绝上游名称；读取旧数据时不拦，公开层会过滤掉。
    from app import model_anonymity as anonymity

    for model in models:
        anonymity.assert_public_identity(model.public_id, "public_id")
        anonymity.assert_public_identity(model.display_name, "display_name")

    credential_kind = str(data.get("credential_kind") or (existing["credential_kind"] if existing else "none")).strip()
    # 显式传空字符串表示清空旧引用；只有字段缺省时才沿用 existing。
    credential_ref = str(
        data["credential_ref"] if "credential_ref" in data
        else (existing["credential_ref"] if existing else "")
    ).strip()
    credential_secret = existing["credential_secret"] if existing is not None else ""
    supplied_secret = data.get("credential_secret")
    # vault 接线缺口修复（P0-1）：此前 vault 形态不传 secret 也能落库（无密钥
    # 的 vault 渠道），且密钥未配时要等 seal() 抛 500 才暴露。改为在落库前
    # 显式校验，与管理台 model-flow 的 _validate_model_credential 同口径：
    # 缺 secret 报 422，密钥未配/过短报 503，不再沉底成通用 500。
    if credential_kind == "vault":
        if not supplied_secret and not (existing is not None and existing["credential_secret"]):
            raise ApiError(422, "CREDENTIAL_SECRET_REQUIRED", "选择后台加密保存时必须填写 API Key")
        if supplied_secret and not vault_ready():
            raise ApiError(
                503, "GW_SECRET_KEY_MISSING",
                "服务器尚未配置 GW_SECRET_KEY，无法加密保存 API Key；请先配置后重启服务",
            )
    if supplied_secret:
        credential_secret = seal(str(supplied_secret))
    if credential_kind != "vault":
        credential_secret = ""

    config_id = existing["id"] if existing is not None else f"gwch_{new_id()[:12]}"
    config = ChannelConfig(
        id=config_id,
        name=str(data.get("name") or (existing["name"] if existing else "")).strip(),
        kind=kind,
        provider=str(data.get("provider") or (existing["provider"] if existing else "")).strip(),
        source_type=cls.source_type,
        base_url=str(data.get("base_url") or (existing["base_url"] if existing else "")).strip().rstrip("/"),
        credential_kind=credential_kind,
        credential_ref=credential_ref,
        credential_secret=credential_secret,
        authorization_ref=str(data.get("authorization_ref") or (existing["authorization_ref"] if existing else "")).strip(),
        models=models,
        priority=int(data.get("priority") if data.get("priority") is not None else (existing["priority"] if existing else 100)),
        weight=int(data.get("weight") if data.get("weight") is not None else (existing["weight"] if existing else 1)),
        enabled=bool(data.get("enabled") if data.get("enabled") is not None else (bool(existing["enabled"]) if existing else True)),
        health=_loads(existing["health_json"], {}) if existing is not None else {},
    )
    if not config.name:
        raise ApiError(422, "CHANNEL_NAME_REQUIRED", "渠道名称不能为空")
    if not config.provider:
        raise ApiError(422, "CHANNEL_PROVIDER_REQUIRED", "必须声明上游提供方（用于身份披露）")
    if not config.base_url.startswith(("http://", "https://")):
        raise ApiError(422, "CHANNEL_BASE_URL_INVALID", "base_url 必须是 http(s) 地址")
    if config.priority < 0 or config.weight <= 0:
        raise ApiError(422, "CHANNEL_ROUTING_INVALID", "priority 不能为负，weight 必须为正")
    try:
        build_channel(config).validate()
    except Exception as exc:  # ChannelError
        raise ApiError(422, getattr(exc, "code", "CHANNEL_INVALID"), str(exc)) from exc
    return config


def _channel_owner(connection, data: dict[str, Any], existing: Any | None = None) -> str | None:
    raw = data.get("org_id", existing["org_id"] if existing is not None else None)
    org_id = str(raw).strip() if raw else None
    if org_id:
        row = connection.execute("SELECT 1 AS present FROM mt_orgs WHERE id=?", (org_id,)).fetchone()
        if row is None:
            raise ApiError(422, "CHANNEL_ORG_NOT_FOUND", "渠道归属组织不存在")
    return org_id


def _insert_channel(connection, config: ChannelConfig, org_id: str | None) -> None:
    at = now_ms()
    connection.execute(
        """INSERT INTO gw_channels
        (id,org_id,name,kind,provider,source_type,base_url,credential_kind,credential_ref,credential_secret,
         authorization_ref,models_json,priority,weight,enabled,health_json,created_at_ms,updated_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)""",
        (
            config.id, org_id, config.name, config.kind, config.provider, config.source_type, config.base_url,
            config.credential_kind, config.credential_ref, config.credential_secret, config.authorization_ref,
            json.dumps([model.to_dict() for model in config.models], ensure_ascii=False),
            config.priority, config.weight, 1 if config.enabled else 0,
            json.dumps(config.health, ensure_ascii=False), at, at,
        ),
    )


def create_channel(connection, data: dict[str, Any], actor: str) -> dict[str, Any]:
    config = _build_from_input(data)
    org_id = _channel_owner(connection, data)
    _insert_channel(connection, config, org_id)
    write_audit(connection, actor, "channel.create", config.id,
                {"kind": config.kind, "source_type": config.source_type, "org_id": org_id})
    row = connection.execute("SELECT * FROM gw_channels WHERE id=?", (config.id,)).fetchone()
    return channel_view(row)


def update_channel(connection, channel_id: str, data: dict[str, Any], actor: str) -> dict[str, Any]:
    existing = connection.execute("SELECT * FROM gw_channels WHERE id=?", (channel_id,)).fetchone()
    if existing is None:
        raise ApiError(404, "CHANNEL_NOT_FOUND", "渠道不存在")
    config = _build_from_input(data, existing)
    org_id = _channel_owner(connection, data, existing)
    at = now_ms()
    connection.execute(
        """UPDATE gw_channels SET org_id=?,name=?,kind=?,provider=?,source_type=?,base_url=?,credential_kind=?,
        credential_ref=?,credential_secret=?,authorization_ref=?,models_json=?,priority=?,weight=?,enabled=?,
        updated_at_ms=? WHERE id=?""",
        (
            org_id, config.name, config.kind, config.provider, config.source_type, config.base_url,
            config.credential_kind, config.credential_ref, config.credential_secret, config.authorization_ref,
            json.dumps([model.to_dict() for model in config.models], ensure_ascii=False),
            config.priority, config.weight, 1 if config.enabled else 0, at, channel_id,
        ),
    )
    write_audit(connection, actor, "channel.update", channel_id, {"kind": config.kind, "source_type": config.source_type})
    row = connection.execute("SELECT * FROM gw_channels WHERE id=?", (channel_id,)).fetchone()
    return channel_view(row)


def disable_channel(connection, channel_id: str, actor: str) -> None:
    cursor = connection.execute(
        "UPDATE gw_channels SET enabled=0,updated_at_ms=? WHERE id=? AND enabled=1", (now_ms(), channel_id)
    )
    if cursor.rowcount != 1:
        exists = connection.execute("SELECT 1 AS present FROM gw_channels WHERE id=?", (channel_id,)).fetchone()
        if exists is None:
            raise ApiError(404, "CHANNEL_NOT_FOUND", "渠道不存在")
    write_audit(connection, actor, "channel.disable", channel_id, {})


def list_channels(connection, include_disabled: bool = True) -> list[dict[str, Any]]:
    sql = "SELECT * FROM gw_channels"
    if not include_disabled:
        sql += " WHERE enabled=1"
    sql += " ORDER BY priority DESC, id"
    return [channel_view(row) for row in connection.execute(sql).fetchall()]


def get_channel(connection, channel_id: str) -> Any:
    row = connection.execute("SELECT * FROM gw_channels WHERE id=?", (channel_id,)).fetchone()
    if row is None:
        raise ApiError(404, "CHANNEL_NOT_FOUND", "渠道不存在")
    return row


def save_probe(connection, channel_id: str, result: dict[str, Any], actor: str) -> dict[str, Any]:
    connection.execute(
        "UPDATE gw_channels SET health_json=?,updated_at_ms=? WHERE id=?",
        (json.dumps(result, ensure_ascii=False), now_ms(), channel_id),
    )
    write_audit(connection, actor, "channel.probe", channel_id, {"ok": result.get("ok"), "status": result.get("status")})
    row = get_channel(connection, channel_id)
    return channel_view(row)


def routes_for_model(connection, public_id: str) -> list[tuple[Any, ModelSpec]]:
    """按优先级列出能服务该公开模型且启用的渠道。"""
    rows = connection.execute(
        "SELECT * FROM gw_channels WHERE enabled=1 ORDER BY priority DESC, weight DESC, id"
    ).fetchall()
    routes: list[tuple[Any, ModelSpec]] = []
    for row in rows:
        config = channel_config(row)
        model = config.model(public_id)
        if model is not None:
            routes.append((row, model))
    return routes

def create_request(connection, *, request_id: str, org_id: str, key_id: str, channel_id: str | None,
                   idempotency_key: str | None, public_model: str, upstream_provider: str,
                   upstream_model: str, upstream_version: str, source_type: str, stream: bool) -> None:
    connection.execute(
        """INSERT INTO gw_requests
        (request_id,org_id,key_id,channel_id,idempotency_key,public_model,upstream_provider,
         upstream_model,upstream_version,source_type,stream,status,started_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,'running',?)""",
        (request_id, org_id, key_id, channel_id, idempotency_key, public_model, upstream_provider,
         upstream_model, upstream_version, source_type, 1 if stream else 0, now_ms()),
    )


def find_idempotent(connection, org_id: str, idempotency_key: str) -> Any:
    return connection.execute(
        "SELECT * FROM gw_requests WHERE org_id=? AND idempotency_key=?", (org_id, idempotency_key)
    ).fetchone()


def finish_request(connection, request_id: str, *, status: str, http_status: int | None,
                   error_code: str | None, prompt_tokens: int = 0, completion_tokens: int = 0,
                   total_tokens: int = 0, ttfb_ms: int | None = None) -> None:
    connection.execute(
        """UPDATE gw_requests SET status=?,http_status=?,error_code=?,prompt_tokens=?,completion_tokens=?,
        total_tokens=?,finished_at_ms=?,ttfb_ms=? WHERE request_id=?""",
        (status, http_status, error_code, prompt_tokens, completion_tokens, total_tokens,
         now_ms(), ttfb_ms, request_id),
    )


def record_served_upstream(connection, request_id: str, served_model: str) -> None:
    """把上游**实际**服务模型写进请求审计。

    渠道声明的是 `upstream_model`（可能被上游解析成别名），而运维对账要问的是
    「这一单到底由哪个上游模型服务」。声明值仍在渠道配置里，这里只覆盖请求审计字段。
    """
    connection.execute(
        "UPDATE gw_requests SET upstream_model=? WHERE request_id=?", (served_model, request_id)
    )


def write_usage(connection, *, request_id: str, org_id: str, key_id: str, channel_id: str | None,
                public_model: str, upstream: dict[str, Any], usage: dict[str, Any],
                price: dict[str, Any], amount: int) -> dict[str, Any]:
    existing = connection.execute("SELECT * FROM gw_usage WHERE request_id=?", (request_id,)).fetchone()
    if existing is not None:
        return dict(existing)
    connection.execute(
        """INSERT INTO gw_usage
        (id,request_id,org_id,key_id,channel_id,public_model,upstream_provider,upstream_model,
         upstream_version,source_type,prompt_tokens,cached_tokens,completion_tokens,reasoning_tokens,
         total_tokens,usage_source,input_micros_per_mtok,output_micros_per_mtok,amount_micros,currency,created_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)""",
        (new_id(), request_id, org_id, key_id, channel_id, public_model, upstream["provider"],
         upstream["model"], upstream["version"], upstream["source_type"],
         usage["prompt_tokens"], usage["cached_tokens"], usage["completion_tokens"],
         usage["reasoning_tokens"], usage["total_tokens"], usage["usage_source"],
         int(price.get("input_micros_per_mtok") or 0), int(price.get("output_micros_per_mtok") or 0),
         amount, str(price.get("currency") or "CNY"), now_ms()),
    )
    return dict(connection.execute("SELECT * FROM gw_usage WHERE request_id=?", (request_id,)).fetchone())


def usage_for_request(connection, request_id: str) -> Any:
    return connection.execute("SELECT * FROM gw_usage WHERE request_id=?", (request_id,)).fetchone()


def request_for(connection, request_id: str) -> Any:
    return connection.execute("SELECT * FROM gw_requests WHERE request_id=?", (request_id,)).fetchone()


def reservation_for(connection, request_id: str) -> Any:
    return connection.execute("SELECT * FROM gw_reservations WHERE request_id=?", (request_id,)).fetchone()


def usage_list(connection, *, org_id: str, key_id: str | None = None, limit: int = DEFAULT_LIST_LIMIT, offset: int = 0) -> list[dict[str, Any]]:
    sql = "SELECT * FROM gw_usage WHERE org_id=?"
    params: list[Any] = [org_id]
    if key_id:
        sql += " AND key_id=?"
        params.append(key_id)
    sql += " ORDER BY created_at_ms DESC, id DESC LIMIT ? OFFSET ?"
    params.append(max(MIN_PAGE_SIZE, min(int(limit), MAX_PAGE_SIZE)))
    params.append(max(NON_NEGATIVE, int(offset)))
    return [dict(row) for row in connection.execute(sql, params).fetchall()]


def usage_count(connection, *, org_id: str, key_id: str | None = None) -> int:
    sql = "SELECT COUNT(*) AS n FROM gw_usage WHERE org_id=?"
    params: list[Any] = [org_id]
    if key_id:
        sql += " AND key_id=?"
        params.append(key_id)
    return int(connection.execute(sql, params).fetchone()["n"])


def logs(connection, *, org_id: str, limit: int = DEFAULT_LIST_LIMIT, offset: int = 0) -> list[dict[str, Any]]:
    rows = connection.execute(
        "SELECT * FROM gw_requests WHERE org_id=? ORDER BY started_at_ms DESC LIMIT ? OFFSET ?",
        (org_id, max(MIN_PAGE_SIZE, min(int(limit), MAX_PAGE_SIZE)), max(NON_NEGATIVE, int(offset))),
    ).fetchall()
    return [dict(row) for row in rows]


def logs_count(connection, *, org_id: str) -> int:
    return int(connection.execute(
        "SELECT COUNT(*) AS n FROM gw_requests WHERE org_id=?", (org_id,)
    ).fetchone()["n"])


def write_audit(connection, actor: str, action: str, target: str, detail: dict[str, Any]) -> None:
    connection.execute(
        "INSERT INTO gw_audit(id,actor,action,target,detail_json,created_at_ms) VALUES(?,?,?,?,?,?)",
        (new_id(), actor, action, target, json.dumps(detail, ensure_ascii=False), now_ms()),
    )


def audit_list(connection, limit: int = DEFAULT_LIST_LIMIT, offset: int = 0) -> list[dict[str, Any]]:
    rows = connection.execute(
        "SELECT * FROM gw_audit ORDER BY created_at_ms DESC LIMIT ? OFFSET ?",
        (max(MIN_PAGE_SIZE, min(int(limit), MAX_PAGE_SIZE)), max(NON_NEGATIVE, int(offset))),
    ).fetchall()
    return [dict(row) for row in rows]


def audit_count(connection) -> int:
    return int(connection.execute("SELECT COUNT(*) AS n FROM gw_audit").fetchone()["n"])


def reconcile(connection, org_id: str) -> dict[str, Any]:
    """用量侧金额 vs 钱包侧实际扣款；套餐额度覆盖的 token 不再向钱包收钱。"""
    usage_rows = connection.execute(
        """SELECT u.request_id,u.amount_micros,u.total_tokens,
        COALESCE((SELECT SUM(q.consumed_delta) FROM mt_quota_ledger q
          WHERE q.source_id=u.request_id AND q.reason='consumption' AND q.unit='token'),0) AS quota_tokens
        FROM gw_usage u WHERE u.org_id=?""", (org_id,),
    ).fetchall()
    usage_micros = sum(int(row["amount_micros"]) for row in usage_rows)
    quota_tokens = sum(int(row["quota_tokens"]) for row in usage_rows)
    wallet_micros_total = sum(
        wallet_micros(int(row["amount_micros"]),
                      max(NON_NEGATIVE, int(row["total_tokens"]) - int(row["quota_tokens"])),
                      int(row["total_tokens"]))
        for row in usage_rows
    )
    expected_minor = sum(
        to_minor(wallet_micros(int(row["amount_micros"]),
                               max(NON_NEGATIVE, int(row["total_tokens"]) - int(row["quota_tokens"])),
                               int(row["total_tokens"])))
        for row in usage_rows
    )
    charged = connection.execute(
        """SELECT COALESCE(SUM(amount_minor),0) FROM mt_ledger_entries
        WHERE org_id=? AND reason='purchase' AND source_type='gateway_usage'""", (org_id,)
    ).fetchone()[0]
    refunded = connection.execute(
        """SELECT COALESCE(SUM(amount_minor),0) FROM mt_ledger_entries
        WHERE org_id=? AND reason='refund' AND source_type='gateway_refund'""", (org_id,)
    ).fetchone()[0]
    return {
        "org_id": org_id,
        "usage_events": len(usage_rows),
        "usage_micros": usage_micros,
        "quota_tokens": quota_tokens,
        "wallet_micros": wallet_micros_total,
        "expected_minor": expected_minor,
        "charged_minor": int(charged),
        "refunded_minor": int(refunded),
        "net_charged_minor": int(charged) - int(refunded),
        "delta_minor": int(charged) - int(refunded) - expected_minor,
    }
