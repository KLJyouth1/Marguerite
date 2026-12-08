"""商业化 HTTP 面：对外商店（无需登录）与运营台（管理员）。

对外只暴露 ``sf_*`` 目录；上游身份不出现在任何公开响应里。
"""
from __future__ import annotations

from typing import Any

from fastapi import APIRouter, Depends, Query, Request

from app.auth import require_admin
from app.config import production_mode
from app.errors import ApiError

from . import store

router = APIRouter()
ADMIN = "/api/commerce/admin"

# HARDCODED-CONSTANTS
# 运营/审计列表分页边界。
DEFAULT_PAGE_LIMIT = 50
PAGE_LIMIT_MAX = 200


def _db(request: Request):
    database = getattr(request.app.state, "gateway_db", None)
    if database is None:
        raise ApiError(500, "STORE_NOT_READY", "商店数据库未初始化")
    return database


async def _body(request: Request) -> dict[str, Any]:
    try:
        payload = await request.json()
    except Exception as exc:  # noqa: BLE001
        raise ApiError(422, "BODY_INVALID", "请求体必须是 JSON 对象") from exc
    if not isinstance(payload, dict):
        raise ApiError(422, "BODY_INVALID", "请求体必须是 JSON 对象")
    return payload


def _available_ids(connection) -> set[str]:
    from app.gateway import store as gw_store

    ids: set[str] = set()
    for channel in gw_store.list_channels(connection, include_disabled=False):
        for model in channel["models"]:
            ids.add(str(model["public_id"]))
    return ids


# ---------------------------------------------------------------- 对外商店
@router.get("/api/store/catalog")
def public_catalog(request: Request):
    import os

    from ..multitenant.payments import PaymentService
    from ..multitenant.wechat_pay import env_config as wechat_env_config

    with _db(request).transaction() as connection:
        catalog = store.public_catalog(connection, available_ids=_available_ids(connection))
    catalog["source"] = "live"
    # 支付渠道由服务器环境决定，官网据此渲染可用的付款方式，不再硬编码 sandbox。
    catalog["payments"] = {
        "methods": PaymentService(_db(request)).available_providers(),
        "wechat": bool(wechat_env_config()),
        # 与 available_providers() 用同一口径 production_mode()（MARGUERITE_ENV
        # 为 production/prod 时才算生产）；旧写法用 startswith("prod") 判断，
        # 与 production_mode() 不一致时 methods 与 sandbox 标志会互相矛盾。
        "sandbox": bool(os.environ.get("SANDBOX_PAYMENT_SECRET", "")) and not production_mode(),
    }
    return catalog


@router.get("/api/store/models")
def public_models(request: Request):
    with _db(request).transaction() as connection:
        return {"data": store.public_catalog(connection, available_ids=_available_ids(connection))["models"]}


@router.get("/api/store/token-packs")
def public_packs(request: Request):
    with _db(request).transaction() as connection:
        return {"data": store.list_packs(connection)}


# ---------------------------------------------------------------- 运营台
@router.get(f"{ADMIN}/overview")
def overview(request: Request, _: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        data = store.overview(connection)
        data["routable_models"] = sorted(_available_ids(connection))
    return data


@router.get(f"{ADMIN}/models")
def admin_models(request: Request, _: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        rows = store.list_models(connection)
        data = []
        for row in rows:
            view = store.model_view(row)
            view["aliases"] = store.aliases_for(connection, row["id"])
            data.append(view)
        routable = _available_ids(connection)
    for item in data:
        item["routable"] = item["id"] in routable
    return {"data": data}


@router.post(f"{ADMIN}/models", status_code=201)
async def create_model(request: Request, identity: dict = Depends(require_admin)):
    payload = await _body(request)
    with _db(request).transaction() as connection:
        return store.create_model(connection, payload, identity["admin_user_id"])


@router.put(f"{ADMIN}/models/{{model_id}}")
async def update_model(model_id: str, request: Request, identity: dict = Depends(require_admin)):
    payload = await _body(request)
    with _db(request).transaction() as connection:
        return store.update_model(connection, model_id, payload, identity["admin_user_id"])


@router.post(f"{ADMIN}/models/{{model_id}}/status")
async def set_model_status(model_id: str, request: Request, identity: dict = Depends(require_admin)):
    payload = await _body(request)
    with _db(request).transaction() as connection:
        return store.set_model_status(connection, model_id, str(payload.get("status") or ""),
                                      identity["admin_user_id"])


@router.post(f"{ADMIN}/models/{{model_id}}/aliases", status_code=201)
async def add_alias(model_id: str, request: Request, identity: dict = Depends(require_admin)):
    payload = await _body(request)
    with _db(request).transaction() as connection:
        return store.add_alias(connection, model_id, str(payload.get("alias") or ""),
                               str(payload.get("note") or ""), identity["admin_user_id"])


@router.delete(f"{ADMIN}/aliases/{{alias}}")
def remove_alias(alias: str, request: Request, identity: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        return store.remove_alias(connection, alias, identity["admin_user_id"])


@router.post(f"{ADMIN}/models/sync")
def sync_models(request: Request, identity: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        return store.sync_from_channels(connection, identity["admin_user_id"])


@router.get(f"{ADMIN}/rights")
def admin_rights(request: Request, _: dict = Depends(require_admin)):
    # 旧 sf_rights 已退役；后台只读的能力字典与公开目录同一份 mt_feature_catalog。
    with _db(request).transaction() as connection:
        return {"data": store.feature_catalog(connection),
                "source": store.FEATURE_SOURCE}


@router.get(f"{ADMIN}/plans")
def admin_plans(request: Request, _: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        return {"data": store.list_plans(connection, active_only=False),
                "feature_catalog": store.feature_catalog(connection)}


@router.put(f"{ADMIN}/plans/{{code}}")
async def update_plan(code: str, request: Request, identity: dict = Depends(require_admin)):
    payload = await _body(request)
    with _db(request).transaction() as connection:
        return store.update_plan(connection, code, payload, identity["admin_user_id"])


@router.get(f"{ADMIN}/packs")
def admin_packs(request: Request, _: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        return {"data": store.list_packs(connection, active_only=False)}


@router.post(f"{ADMIN}/packs", status_code=201)
async def create_pack(request: Request, identity: dict = Depends(require_admin)):
    payload = await _body(request)
    with _db(request).transaction() as connection:
        return store.create_pack(connection, payload, identity["admin_user_id"])


@router.put(f"{ADMIN}/packs/{{pack_id}}")
async def update_pack(pack_id: str, request: Request, identity: dict = Depends(require_admin)):
    payload = await _body(request)
    with _db(request).transaction() as connection:
        return store.update_pack(connection, pack_id, payload, identity["admin_user_id"])


@router.post(f"{ADMIN}/packs/{{pack_id}}/issue")
async def issue_pack(pack_id: str, request: Request, identity: dict = Depends(require_admin)):
    payload = await _body(request)
    org_id = str(payload.get("org_id") or "").strip()
    if not org_id:
        raise ApiError(422, "ORG_REQUIRED", "必须指定组织 ID")
    with _db(request).transaction() as connection:
        return store.issue_pack(
            connection, org_id=org_id, pack_id=pack_id,
            actor=identity["admin_user_id"],
            idempotency_key=str(payload.get("idempotency_key") or ""),
            note=str(payload.get("note") or ""),
        )


@router.get(f"{ADMIN}/orders")
def admin_orders(request: Request, org_id: str | None = None, limit: int = Query(default=DEFAULT_PAGE_LIMIT, ge=1, le=PAGE_LIMIT_MAX),
                 _: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        return {"data": store.list_orders(connection, org_id=org_id, limit=limit)}


@router.get(f"{ADMIN}/audit")
def admin_audit(request: Request, limit: int = Query(default=DEFAULT_PAGE_LIMIT, ge=1, le=PAGE_LIMIT_MAX),
                _: dict = Depends(require_admin)):
    with _db(request).transaction() as connection:
        rows = connection.execute(
            "SELECT id,actor,action,target,detail_json,created_at_ms FROM sf_audit "
            "ORDER BY created_at_ms DESC LIMIT ?", (limit,)
        ).fetchall()
    return {"data": [
        {"id": row["id"], "actor": row["actor"], "action": row["action"], "target": row["target"],
         "detail": row["detail_json"], "created_at_ms": int(row["created_at_ms"])}
        for row in rows
    ]}
