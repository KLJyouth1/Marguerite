"""统一运营台的聚合能力。

把「接入模型 → 写对外身份 → 上架」「输入/输出成本」「星辰与重置卡」收敛成
少量管理员动作；底层仍调用网关、商业化与计费模块，不复制业务规则。
"""
from __future__ import annotations

import json
import os
import time
from typing import Any, Literal

from fastapi import APIRouter, Depends, Query, Request
from pydantic import BaseModel, ConfigDict, Field, field_validator

from app.auth import require_admin
from app.commerce import store as commerce_store
from app.errors import ApiError
from app.ecosystem import service as eco_service
from app.gateway import store as gateway_store
from app.gateway.channel import ChannelConfig, ModelSpec, build_channel, channel_class, registered_kinds
from app.gateway.secrets import seal, vault_ready
from app.multitenant.audit import write_audit
from app.multitenant.util import now_ms
from app.rewards import apply as apply_stars
from app.rewards import issue_cards, overview as rewards_overview, revoke_card

router = APIRouter()
ADMIN = "/api/admin"

# 经济参数的协议上限：只作为后台输入的硬边界，运行期生效值仍来自 eco_settings。
ECO_MAX_POINTS_PER_CNY = 1_000_000
ECO_BPS_MAX = 10_000
ECO_MAX_POINTS = 100_000_000
ECO_MAX_OPERATIONS = 10_000
ECO_MAX_MULTIPLIER = 100
ECO_MAX_DURATION_SECONDS = 7_200
ECO_MAX_LOOT_VALUE = 1_000_000_000


def _db(request: Request):
    database = getattr(request.app.state, "gateway_db", None)
    if database is None:
        raise ApiError(500, "GATEWAY_NOT_READY", "网关数据库未初始化")
    return database


def _admin_id(identity: dict) -> str:
    return str(identity.get("admin_user_id") or identity.get("sub") or "admin")


def _routable_models(connection) -> set[str]:
    available: set[str] = set()
    for channel in gateway_store.list_channels(connection, include_disabled=False):
        for model in channel.get("models") or []:
            available.add(str(model.get("public_id") or ""))
    available.discard("")
    return available


def _channel_health_label(health: dict[str, Any] | None) -> str:
    if not health:
        return "未探测"
    if health.get("ok") is True:
        return "正常"
    detail = str(health.get("detail") or health.get("error") or "").strip()
    return f"异常{('：' + detail[:80]) if detail else ''}"


def _validate_model_credential(kind: str, ref: str, secret: str, *, existing_has_secret: bool = False) -> None:
    """接入模型时的凭据组合校验；错误必须在新渠道落库前抛出。"""
    if kind == "env":
        if not ref.strip():
            raise ApiError(422, "CREDENTIAL_REF_REQUIRED", "选择环境变量时必须填写变量名")
        if secret.strip():
            raise ApiError(422, "CREDENTIAL_SECRET_UNEXPECTED", "环境变量方式不接受页面输入的 API Key")
        return
    if kind == "vault":
        if not secret.strip() and not existing_has_secret:
            raise ApiError(422, "CREDENTIAL_SECRET_REQUIRED", "选择后台加密保存时必须填写 API Key")
        if not os.environ.get("GW_SECRET_KEY", "").strip():
            raise ApiError(
                503, "GW_SECRET_KEY_MISSING",
                "服务器尚未配置 GW_SECRET_KEY，无法加密保存 API Key；请先配置后重启服务",
            )
        return
    if kind == "none" and (ref.strip() or secret.strip()):
        raise ApiError(422, "CREDENTIAL_UNEXPECTED", "选择无需凭据时不要填写变量名或 API Key")


class ModelFlowInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)

    public_id: str = Field(min_length=2, max_length=64, pattern=r"^[a-z0-9][a-z0-9._-]*$")
    display_name: str = Field(min_length=1, max_length=80)
    version: str = Field(min_length=1, max_length=80)
    upstream_model: str = Field(min_length=1, max_length=120)
    provider: str = Field(min_length=1, max_length=80)
    base_url: str = Field(min_length=8, max_length=500)
    channel_name: str = Field(default="", max_length=120)
    channel_kind: str = Field(default="openai_self_hosted", max_length=80)
    credential_kind: str = Field(default="env", max_length=20)
    credential_ref: str = Field(default="", max_length=200)
    # 只写不读：vault 形态由 gateway store 用 GW_SECRET_KEY 做信封加密，
    # 响应与审计都不会返回明文。
    credential_secret: str = Field(default="", max_length=4096)
    authorization_ref: str = Field(default="", max_length=200)
    release_stage: str = Field(default="preview", max_length=20)
    context_window: int = Field(default=32768, ge=1024, le=10_000_000)
    max_output: int = Field(default=4096, ge=128, le=1_000_000)
    input_micros_per_mtok: int = Field(default=0, ge=0)
    output_micros_per_mtok: int = Field(default=0, ge=0)
    cached_input_micros_per_mtok: int = Field(default=0, ge=0)
    capabilities: list[str] = Field(default_factory=lambda: ["stream", "tools"])
    summary: str = Field(default="", max_length=400)
    publish: bool = False

    @field_validator("base_url")
    @classmethod
    def _base_url(cls, value: str) -> str:
        if not value.startswith(("http://", "https://")):
            raise ValueError("base_url 必须是 http(s) 地址")
        return value.rstrip("/")

    @field_validator("credential_kind")
    @classmethod
    def _credential_kind(cls, value: str) -> str:
        if value not in {"none", "env", "vault"}:
            raise ValueError("credential_kind 只能是 none / env / vault")
        return value

    @field_validator("capabilities")
    @classmethod
    def _capabilities(cls, value: list[str]) -> list[str]:
        allowed = {"stream", "tools", "json", "vision", "reasoning"}
        chosen = []
        for item in value:
            key = str(item).strip().lower()
            if key and key not in allowed:
                raise ValueError(f"能力 {key} 不在 {', '.join(sorted(allowed))} 内")
            if key and key not in chosen:
                chosen.append(key)
        return chosen


@router.get(f"{ADMIN}/model-flow")
def model_flow(request: Request, _: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        channels = gateway_store.list_channels(connection, include_disabled=True)
        rows = commerce_store.list_models(connection)
        routable = _routable_models(connection)
        catalog = []
        for row in rows:
            item = commerce_store.model_view(row)
            item["aliases"] = commerce_store.aliases_for(connection, row["id"])
            item["routable"] = item["id"] in routable
            item["channel_names"] = [
                channel["name"] for channel in channels
                if any(model.get("public_id") == item["id"] for model in channel.get("models") or [])
            ]
            catalog.append(item)
        catalog_ids = {item["id"] for item in catalog}
        routed_without_catalog = sorted(routable - catalog_ids)
    return {
        "channels": [
            {
                "id": channel["id"],
                "name": channel["name"],
                "kind": channel["kind"],
                "provider": channel["provider"],
                "base_url": channel["base_url"],
                "credential_kind": channel["credential_kind"],
                "credential_ref": channel["credential_ref"],
                "authorization_ref": channel["authorization_ref"],
                "has_secret": channel["has_secret"],
                "enabled": channel["enabled"],
                "priority": channel["priority"],
                "weight": channel["weight"],
                "health": channel.get("health") or {},
                "health_label": _channel_health_label(channel.get("health") or {}),
                "models": [
                    {
                        "public_id": model.get("public_id"),
                        "upstream_model": model.get("upstream_model"),
                        "version": model.get("version"),
                    }
                    for model in channel.get("models") or []
                ],
            }
            for channel in channels
        ],
        "catalog": catalog,
        "routed_without_catalog": routed_without_catalog,
        "channel_kinds": [
            {"kind": kind, "label": kind.replace("_", " ")}
            for kind in sorted(registered_kinds())
        ],
        # 密钥库启用状态必须如实反映 GW_SECRET_KEY 是否可用：只判「变量非空」
        # 会撒谎（配了但短于 16 字符时 seal() 仍抛 500）。口径集中在
        # app/gateway/secrets.py 的 vault_ready()（至少 16 字符）。
        "vault_ready": vault_ready(),
        "summary": {
            "channels": len(channels),
            "enabled_channels": sum(1 for item in channels if item["enabled"]),
            "catalog": len(catalog),
            "published": sum(1 for item in catalog if item["status"] == "published"),
            "drafts": sum(1 for item in catalog if item["status"] == "draft"),
            "routable": len(routable),
        },
        "guide": [
            "先填上游渠道与一个对外模型身份，保存时会在同一事务里写渠道和模型目录。",
            "上游名只给管理员看；对外目录、响应头与模型列表只出现 public_id。",
            "勾选“保存后立即上架”才会进入对外目录；未接入渠道的草稿会被拒绝上架。",
        ],
    }


@router.post(f"{ADMIN}/model-flow", status_code=201)
def create_model_flow(payload: ModelFlowInput, request: Request,
                      identity: dict = Depends(require_admin)):
    actor = _admin_id(identity)
    _validate_model_credential(
        payload.credential_kind, payload.credential_ref, payload.credential_secret
    )
    with _db(request).transaction() as connection:
        if connection.execute("SELECT 1 FROM sf_models WHERE id=?", (payload.public_id,)).fetchone():
            raise ApiError(409, "MODEL_EXISTS", f"{payload.public_id} 已在模型目录里，请直接上架或编辑")
        for channel in gateway_store.list_channels(connection, include_disabled=True):
            if any(model.get("public_id") == payload.public_id for model in channel.get("models") or []):
                raise ApiError(
                    409, "MODEL_ROUTE_EXISTS",
                    f"{payload.public_id} 已由渠道「{channel['name']}」提供；请在列表里上架，避免重复渠道",
                )
        capabilities = {
            "stream": "stream" in payload.capabilities,
            "tools": "tools" in payload.capabilities,
            "json": "json" in payload.capabilities,
            "vision": "vision" in payload.capabilities,
            "reasoning": "reasoning" in payload.capabilities,
            "context_window": payload.context_window,
            "max_output": payload.max_output,
        }
        channel_name = payload.channel_name or f"{payload.display_name} 渠道"
        channel = gateway_store.create_channel(connection, {
            "name": channel_name,
            "kind": payload.channel_kind,
            "provider": payload.provider,
            "base_url": payload.base_url,
            "credential_kind": payload.credential_kind,
            "credential_ref": payload.credential_ref,
            "credential_secret": payload.credential_secret,
            "authorization_ref": payload.authorization_ref,
            "priority": 100,
            "weight": 1,
            "models": [{
                "public_id": payload.public_id,
                "upstream_model": payload.upstream_model,
                "version": payload.version,
                "display_name": payload.display_name,
                "capabilities": capabilities,
                "price": {
                    "currency": "CNY",
                    "input_micros_per_mtok": payload.input_micros_per_mtok,
                    "output_micros_per_mtok": payload.output_micros_per_mtok,
                    "cached_input_micros_per_mtok": payload.cached_input_micros_per_mtok,
                },
            }],
        }, actor)
        model = commerce_store.create_model(connection, {
            "id": payload.public_id,
            "display_name": payload.display_name,
            "family": "",
            "vendor": "Marguerite",
            "version": payload.version,
            "release_stage": payload.release_stage,
            "context_window": payload.context_window,
            "max_output": payload.max_output,
            "capabilities": payload.capabilities,
            "summary": payload.summary,
            "highlights": [],
            "tier_ids": [],
            "status": "published" if payload.publish else "draft",
            "sort_order": 500,
            "pricing": {
                "input_micros_per_mtok": payload.input_micros_per_mtok,
                "output_micros_per_mtok": payload.output_micros_per_mtok,
                "cached_input_micros_per_mtok": payload.cached_input_micros_per_mtok,
            },
        }, actor)
        model["routable"] = True
        model["channel_names"] = [channel["name"]]
        write_audit(
            connection, org_id=None, actor_type="admin", actor_id=actor,
            action="model_flow.create", object_type="model", object_id=payload.public_id,
            after={"channel_id": channel["id"], "published": payload.publish,
                   "upstream_provider": payload.provider, "upstream_model": payload.upstream_model},
        )
    return {
        "model": model,
        "channel": {"id": channel["id"], "name": channel["name"]},
        "published": payload.publish,
        "message": "已保存并上架" if payload.publish else "已保存为草稿；确认价格与渠道后再上架",
    }


class ModelProbeInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)

    provider: str = Field(min_length=1, max_length=80)
    base_url: str = Field(min_length=8, max_length=500)
    channel_kind: str = Field(default="openai_self_hosted", max_length=80)
    credential_kind: Literal["none", "env", "vault"] = "vault"
    credential_ref: str = Field(default="", max_length=200)
    credential_secret: str = Field(default="", max_length=4096)
    authorization_ref: str = Field(default="", max_length=200)

    @field_validator("base_url")
    @classmethod
    def _probe_base_url(cls, value: str) -> str:
        if not value.startswith(("http://", "https://")):
            raise ValueError("base_url 必须是 http(s) 地址")
        return value.rstrip("/")


@router.post(f"{ADMIN}/model-flow/probe")
async def probe_model_flow(payload: ModelProbeInput, _: dict = Depends(require_admin)):
    """保存前探测未落库的渠道；密钥只用于本次请求，不写数据库。"""
    _validate_model_credential(
        payload.credential_kind, payload.credential_ref, payload.credential_secret
    )
    try:
        channel_cls = channel_class(payload.channel_kind)
    except Exception as exc:
        raise ApiError(422, "CHANNEL_KIND_UNKNOWN", str(exc)) from exc
    sealed = seal(payload.credential_secret) if payload.credential_kind == "vault" else ""
    config = ChannelConfig(
        id="probe", name="保存前连接测试", kind=payload.channel_kind,
        provider=payload.provider, source_type=channel_cls.source_type,
        base_url=payload.base_url, credential_kind=payload.credential_kind,
        credential_ref=payload.credential_ref, credential_secret=sealed,
        authorization_ref=payload.authorization_ref,
        models=(ModelSpec(public_id="probe", upstream_model="probe", version="probe"),),
        priority=100, weight=1, enabled=True, health={},
    )
    try:
        channel = build_channel(config)
        channel.validate()
    except Exception as exc:
        raise ApiError(422, getattr(exc, "code", "CHANNEL_INVALID"), str(exc)) from exc
    health = await channel.probe()
    ok = health.get("ok")
    return {
        "ok": ok,
        "health": health,
        "message": (
            "连接测试通过" if ok is True
            else str(health.get("detail") or ("该渠道无需后台凭证探测" if ok is None else "连接测试未通过"))
        ),
    }


class EconomySettingsInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True, extra="forbid")

    points_per_cny: int = Field(ge=1, le=ECO_MAX_POINTS_PER_CNY)
    # 单向：只有「余额/直接支付 → 积分」；积分不可兑回余额。
    credit_to_points_bps: int = Field(ge=0, le=ECO_BPS_MAX)
    exchange_min_credits_cents: int = Field(ge=1, le=ECO_MAX_POINTS)
    daily_exchange_cap_credits_cents: int = Field(ge=1, le=ECO_MAX_POINTS)
    exchange_daily_operations: int = Field(ge=1, le=ECO_MAX_OPERATIONS)
    game_daily_earn_cap_points: int = Field(ge=0, le=ECO_MAX_POINTS)
    game_max_points_per_run_multiplier: int = Field(ge=0, le=ECO_MAX_MULTIPLIER)
    game_max_points_per_run_flat: int = Field(ge=0, le=ECO_MAX_POINTS)
    game_credit_award_bps: int = Field(ge=0, le=ECO_BPS_MAX)
    game_min_duration_seconds: int = Field(ge=0, le=ECO_MAX_DURATION_SECONDS)
    game_max_kill_rate_per_min: int = Field(ge=1, le=ECO_MAX_OPERATIONS)
    game_max_loot_per_kill: int = Field(ge=1, le=ECO_MAX_POINTS)
    game_max_kills: int = Field(ge=1, le=ECO_MAX_OPERATIONS)
    game_max_duration_seconds: int = Field(ge=1, le=ECO_MAX_DURATION_SECONDS)
    game_max_loot_value: int = Field(ge=1, le=ECO_MAX_LOOT_VALUE)


@router.get(f"{ADMIN}/ecosystem/economy")
def get_economy_settings(request: Request, _: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        settings = eco_service.economy_settings(connection)
    return {
        "settings": settings,
        "preview": {
            "points_for_100_cents": eco_service.credits_to_points(100, settings),
            "points_redeemable": False,
        },
    }


@router.put(f"{ADMIN}/ecosystem/economy")
def update_economy_settings(
    payload: EconomySettingsInput, request: Request,
    identity: dict = Depends(require_admin),
):
    actor = _admin_id(identity)
    with _db(request).transaction() as connection:
        before = eco_service.economy_settings(connection)
        updated = {**before, **payload.model_dump()}
        eco_service.validate_economy(updated)
        connection.execute(
            """INSERT INTO eco_settings(key, value_json, updated_at) VALUES('economy', ?, ?)
            ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json, updated_at=excluded.updated_at""",
            (json.dumps(updated, ensure_ascii=False, separators=(",", ":")), time.strftime("%Y-%m-%dT%H:%M:%S+08:00")),
        )
        write_audit(
            connection, org_id=None, actor_type="admin", actor_id=actor,
            action="ecosystem.economy.update", object_type="eco_settings", object_id="economy",
            before=before, after=updated,
        )
    return {
        "settings": updated,
        "preview": {
            "points_for_100_cents": eco_service.credits_to_points(100, updated),
            "points_redeemable": False,
        },
    }


class ChannelCredentialInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)

    credential_kind: Literal["none", "env", "vault"]
    credential_ref: str = Field(default="", max_length=200)
    credential_secret: str = Field(default="", max_length=4096)


@router.post(f"{ADMIN}/model-flow/channels/{{channel_id}}/credential")
def update_model_channel_credential(
    channel_id: str, payload: ChannelCredentialInput, request: Request,
    identity: dict = Depends(require_admin),
):
    """给已有渠道补录或轮换密钥；空密钥表示保留已加密的旧密钥。"""
    actor = _admin_id(identity)
    with _db(request).transaction() as connection:
        existing_row = gateway_store.get_channel(connection, channel_id)
        existing = gateway_store.channel_view(existing_row)
        _validate_model_credential(
            payload.credential_kind, payload.credential_ref, payload.credential_secret,
            existing_has_secret=bool(existing["has_secret"]),
        )
        channel = gateway_store.update_channel(connection, channel_id, {
            "credential_kind": payload.credential_kind,
            "credential_ref": payload.credential_ref,
            "credential_secret": payload.credential_secret,
        }, actor)
        write_audit(
            connection, org_id=None, actor_type="admin", actor_id=actor,
            action="model_flow.credential", object_type="channel", object_id=channel_id,
            after={"credential_kind": channel["credential_kind"], "has_secret": channel["has_secret"]},
        )
    return {
        "channel": channel,
        "message": "渠道密钥已更新；数据库只保存密文" if channel["has_secret"] else "渠道凭据已更新",
    }


@router.post(f"{ADMIN}/model-flow/sync")
def sync_model_flow(request: Request, identity: dict = Depends(require_admin)):
    actor = _admin_id(identity)
    with _db(request).transaction() as connection:
        result = commerce_store.sync_from_channels(connection, actor)
    return {**result, "message": f"扫描 {result['scanned']} 个路由，新增 {len(result['created'])} 个草稿"}


@router.post(f"{ADMIN}/model-flow/{{model_id}}/publish")
def publish_model(model_id: str, request: Request, identity: dict = Depends(require_admin)):
    actor = _admin_id(identity)
    with _db(request).transaction() as connection:
        commerce_store.get_model(connection, model_id)
        if model_id not in _routable_models(connection):
            raise ApiError(
                409, "MODEL_NOT_ROUTABLE",
                "这个模型还没有启用的上游渠道；先接入渠道或启用对应渠道，再上架",
            )
        model = commerce_store.set_model_status(connection, model_id, "published", actor)
        write_audit(
            connection, org_id=None, actor_type="admin", actor_id=actor,
            action="model.publish", object_type="model", object_id=model_id, after={"status": "published"},
        )
    return {**model, "message": "已上架；对外目录会立即出现该模型"}


@router.get(f"{ADMIN}/finance/usage")
def finance_usage(request: Request, days: int = Query(default=30, ge=1, le=365),
                  org_id: str = "", _: dict = Depends(require_admin)):
    end = now_ms()
    start = end - days * 86_400_000
    with _db(request).transaction() as connection:
        try:
            rows = connection.execute(
                """SELECT org_id,public_model,prompt_tokens,cached_tokens,completion_tokens,
                reasoning_tokens,total_tokens,input_micros_per_mtok,output_micros_per_mtok,
                amount_micros,created_at_ms FROM gw_usage
                WHERE created_at_ms>=? AND (?='' OR org_id=?)
                ORDER BY created_at_ms""",
                (start, org_id, org_id),
            ).fetchall()
        except Exception:  # noqa: BLE001 - 老库没有网关用量表
            return {"available": False, "days": days, "rows": [], "by_model": [], "by_org": [],
                    "totals": {}, "note": "当前数据库还没有网关用量表"}
        groups: dict[tuple[str, str, str], dict[str, Any]] = {}
        for row in rows:
            created = int(row["created_at_ms"])
            day = time.strftime("%Y-%m-%d", time.gmtime(created / 1000 + 8 * 3600))
            key = (day, row["public_model"], row["org_id"])
            bucket = groups.setdefault(key, {
                "day": day, "model": row["public_model"], "org_id": row["org_id"],
                "requests": 0, "prompt_tokens": 0, "cached_tokens": 0,
                "completion_tokens": 0, "reasoning_tokens": 0, "total_tokens": 0,
                "input_micros": 0, "output_micros": 0, "amount_micros": 0,
                "input_rate": int(row["input_micros_per_mtok"]),
                "output_rate": int(row["output_micros_per_mtok"]),
            })
            prompt = int(row["prompt_tokens"] or 0)
            cached = min(prompt, int(row["cached_tokens"] or 0))
            completion = int(row["completion_tokens"] or 0)
            input_rate = int(row["input_micros_per_mtok"] or 0)
            output_rate = int(row["output_micros_per_mtok"] or 0)
            # gw_usage 只保存输入/输出单价，缓存价没有单独落列；这里按输入价保守估算。
            input_micros = ((prompt * input_rate + 999_999) // 1_000_000)
            output_micros = ((completion * output_rate + 999_999) // 1_000_000)
            bucket["requests"] += 1
            bucket["prompt_tokens"] += prompt
            bucket["cached_tokens"] += cached
            bucket["completion_tokens"] += completion
            bucket["reasoning_tokens"] += int(row["reasoning_tokens"] or 0)
            bucket["total_tokens"] += int(row["total_tokens"] or 0)
            bucket["input_micros"] += input_micros
            bucket["output_micros"] += output_micros
            bucket["amount_micros"] += int(row["amount_micros"] or 0)
            bucket["input_rate"] = input_rate
            bucket["output_rate"] = output_rate
    by_model: dict[str, dict[str, Any]] = {}
    by_org: dict[str, dict[str, Any]] = {}
    for bucket in groups.values():
        for target, key in ((by_model, bucket["model"]), (by_org, bucket["org_id"])):
            item = target.setdefault(key, {
                "key": key, "requests": 0, "prompt_tokens": 0, "cached_tokens": 0,
                "completion_tokens": 0, "reasoning_tokens": 0, "total_tokens": 0,
                "input_micros": 0, "output_micros": 0, "amount_micros": 0,
            })
            for field in ("requests", "prompt_tokens", "cached_tokens", "completion_tokens",
                          "reasoning_tokens", "total_tokens", "input_micros",
                          "output_micros", "amount_micros"):
                item[field] += bucket[field]
    totals = {field: sum(bucket[field] for bucket in groups.values()) for field in (
        "requests", "prompt_tokens", "cached_tokens", "completion_tokens",
        "reasoning_tokens", "total_tokens", "input_micros", "output_micros", "amount_micros",
    )}
    totals["estimated_micros"] = totals["input_micros"] + totals["output_micros"]
    totals["delta_micros"] = totals["amount_micros"] - totals["estimated_micros"]
    return {
        "available": True,
        "days": days,
        "start_ms": start,
        "end_ms": end,
        # 账单/成本按业务时区出日粒度：北京 00:00 = UTC 前一日 16:00。
        "billing_timezone": "Asia/Shanghai",
        "period_boundary": "自然日按 Asia/Shanghai 00:00 切分（UTC 前一日 16:00）",
        "rows": sorted(groups.values(), key=lambda item: (item["day"], item["model"], item["org_id"]), reverse=True),
        "by_model": sorted(by_model.values(), key=lambda item: item["amount_micros"], reverse=True),
        "by_org": sorted(by_org.values(), key=lambda item: item["amount_micros"], reverse=True),
        "totals": totals,
        "note": "输入成本按 prompt_tokens × 输入单价估算；输出成本按 completion_tokens × 输出单价估算。"
                "实际结算金额来自 gw_usage.amount_micros，二者差异会单独列出。缓存价未单独落列，估算按输入价计算。",
    }


@router.get(f"{ADMIN}/rewards/overview")
def admin_rewards(request: Request, org_id: str = "", _: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        return rewards_overview(connection, org_id=org_id or None)


class StarGrantInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    org_id: str = Field(min_length=1, max_length=120)
    amount: int = Field(ge=1, le=100_000_000)
    reason: str = Field(min_length=1, max_length=300)
    source_id: str = Field(default="", max_length=200)


@router.post(f"{ADMIN}/rewards/grant")
def grant_stars(payload: StarGrantInput, request: Request,
                identity: dict = Depends(require_admin)):
    actor = _admin_id(identity)
    source_id = payload.source_id or f"admin-{now_ms()}"
    with _db(request).transaction() as connection:
        result = apply_stars(
            connection, org_id=payload.org_id, delta=payload.amount, kind="admin",
            reason=payload.reason, source_id=source_id, actor_type="admin", actor_id=actor,
        )
    return {**result, "source_id": source_id, "message": "已发放并写入星辰账本"}


class ResetCardInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    org_id: str = Field(min_length=1, max_length=120)
    count: int = Field(default=1, ge=1, le=100)
    reason: str = Field(min_length=1, max_length=300)
    expires_days: int = Field(default=365, ge=1, le=3650)


@router.post(f"{ADMIN}/rewards/cards")
def create_reset_cards(payload: ResetCardInput, request: Request,
                       identity: dict = Depends(require_admin)):
    actor = _admin_id(identity)
    expires_at = now_ms() + payload.expires_days * 86_400_000
    with _db(request).transaction() as connection:
        cards = issue_cards(
            connection, org_id=payload.org_id, count=payload.count, reason=payload.reason,
            actor=actor, source="admin", expires_at_ms=expires_at,
        )
    return {
        "cards": cards,
        "count": len(cards),
        "message": "口令只显示这一次；关闭后列表只保留尾号",
    }


@router.post(f"{ADMIN}/rewards/cards/{{card_id}}/revoke")
def revoke_reset_card(card_id: str, request: Request, identity: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        return revoke_card(connection, card_id, actor=_admin_id(identity))
