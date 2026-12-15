"""对外商业化层的数据访问：模型身份、订阅权益、Token 商品。

本模块只描述「对外呈现」，不保存上游 provider / model / version。
上游身份留在 ``gw_channels.models_json``，由网关内部路由与对账使用。
"""
from __future__ import annotations

import json
import re
import uuid
from typing import Any

from app.errors import ApiError
from app import model_anonymity as anonymity
from app.billing.features import assert_tier_monotonic, set_tier_features
from app.multitenant.quota import TOKEN_QUOTA_UNIT
from app.multitenant.util import new_id, now_ms

ID_PATTERN = re.compile(r"^[a-z0-9][a-z0-9._-]{1,63}$")
STAGES = ("preview", "ga", "stable", "deprecated", "retired")
STATUSES = ("draft", "published", "hidden")
CATEGORIES = ("workbench", "cloud", "market", "support", "governance")

# HARDCODED-CONSTANTS
# 商品/模型字段长度与分页边界：与运营台表单的输入限制一一对应。
TEXT_LIMIT_DEFAULT = 200
PAGE_LIMIT_MAX = 200
PAGE_LIMIT_DEFAULT = 50
DISPLAY_NAME_MAX = 80
DESCRIPTION_MAX = 400
CODE_MAX = 64
NAME_MAX = 120
DEFAULT_TOKENS = 1_000_000
DEFAULT_VALIDITY_DAYS = 365
DEFAULT_SORT_ORDER = 100
MIN_QUANTITY = 1
NON_NEGATIVE = 0
KEY_LIMIT_UNLIMITED = -1
SOFT_LIMIT_RATIO = 0.8


def _loads(value: Any, default):
    if value is None or value == "":
        return default
    try:
        parsed = json.loads(value) if isinstance(value, str) else value
    except (TypeError, ValueError):
        return default
    return parsed if isinstance(parsed, type(default)) else default


def _text(value: Any, field: str, *, required: bool = False, limit: int = TEXT_LIMIT_DEFAULT) -> str:
    text = str(value if value is not None else "").strip()
    if required and not text:
        raise ApiError(422, "FIELD_REQUIRED", f"{field} 不能为空")
    if len(text) > limit:
        raise ApiError(422, "FIELD_TOO_LONG", f"{field} 超过 {limit} 字符")
    return text


def _int(value: Any, field: str, *, minimum: int | None = None, default: int = 0) -> int:
    if value is None or value == "":
        return default
    try:
        number = int(value)
    except (TypeError, ValueError) as exc:
        raise ApiError(422, "FIELD_TYPE", f"{field} 必须是整数") from exc
    if minimum is not None and number < minimum:
        raise ApiError(422, "FIELD_RANGE", f"{field} 不能小于 {minimum}")
    return number


def _list(value: Any, field: str, allowed: tuple[str, ...] | None = None) -> list[str]:
    if value is None:
        return []
    if isinstance(value, str):
        value = [item.strip() for item in value.replace("\n", ",").split(",") if item.strip()]
    if not isinstance(value, list):
        raise ApiError(422, "FIELD_TYPE", f"{field} 必须是数组")
    items: list[str] = []
    for entry in value:
        text = str(entry).strip()
        if not text:
            continue
        if allowed is not None and text not in allowed:
            raise ApiError(422, "FIELD_VALUE", f"{field} 含未知取值：{text}")
        if text not in items:
            items.append(text)
    return items


def audit(connection, actor: str, action: str, target: str, detail: dict[str, Any] | None = None) -> None:
    connection.execute(
        "INSERT INTO sf_audit(id,actor,action,target,detail_json,created_at_ms) VALUES(?,?,?,?,?,?)",
        (new_id(), actor, action, target,
         json.dumps(detail or {}, ensure_ascii=False, sort_keys=True), now_ms()),
    )


# ---------------------------------------------------------------- 模型身份
def model_view(row: Any, *, admin: bool = True) -> dict[str, Any]:
    view = {
        "id": row["id"],
        "display_name": row["display_name"],
        "family": row["family"],
        "vendor": row["vendor"],
        "version": row["version"],
        "release_stage": row["release_stage"],
        "release_date": row["release_date"],
        "context_window": int(row["context_window"]),
        "max_output": int(row["max_output"]),
        "capabilities": _loads(row["capabilities_json"], []),
        "summary": row["summary"],
        "highlights": _loads(row["highlights_json"], []),
        "tier_ids": _loads(row["tier_ids_json"], []),
        "status": row["status"],
        "sort_order": int(row["sort_order"]),
        "pricing": {
            "currency": row["currency"],
            "input_micros_per_mtok": int(row["price_input_micros_per_mtok"]),
            "output_micros_per_mtok": int(row["price_output_micros_per_mtok"]),
            "cached_input_micros_per_mtok": int(row["price_cached_input_micros_per_mtok"]),
        },
        "updated_at_ms": int(row["updated_at_ms"]),
    }
    if admin:
        view["aliases"] = []
    return view


def public_model_card(row: Any, *, available: bool | None = None) -> dict[str, Any]:
    # 公共卡只使用 Marguerite 身份；vendor/family/owned_by 不跟随管理员表单，
    # 即使运营把上游名误填进目录，也不会从这里漏给非管理员。
    display_name = anonymity.public_display_name(row["id"], row["display_name"])
    card = {
        "id": row["id"],
        "object": "model",
        "created": int(row["created_at_ms"]) // 1000,
        "owned_by": anonymity.PUBLIC_OWNER,
        "display_name": display_name,
        "family": anonymity.public_family(row["family"]),
        "vendor": anonymity.PUBLIC_VENDOR,
        "version": anonymity.public_version(row["version"]),
        "release_stage": row["release_stage"],
        "release_date": row["release_date"],
        "context_window": int(row["context_window"]),
        "max_output": int(row["max_output"]),
        "capabilities": _loads(row["capabilities_json"], []),
        "summary": anonymity.public_summary(row["summary"], display_name),
        "highlights": anonymity.public_highlights(_loads(row["highlights_json"], []), display_name),
        "pricing": {
            "currency": row["currency"],
            "input_micros_per_mtok": int(row["price_input_micros_per_mtok"]),
            "output_micros_per_mtok": int(row["price_output_micros_per_mtok"]),
            "cached_input_micros_per_mtok": int(row["price_cached_input_micros_per_mtok"]),
        },
    }
    if available is not None:
        card["available"] = available
    return card


def aliases_for(connection, model_id: str) -> list[dict[str, Any]]:
    rows = connection.execute(
        "SELECT alias,note FROM sf_model_aliases WHERE model_id=? ORDER BY alias", (model_id,)
    ).fetchall()
    return [{"alias": row["alias"], "note": row["note"]} for row in rows]


def list_models(connection, *, statuses: tuple[str, ...] | None = None) -> list[Any]:
    if statuses:
        marks = ",".join("?" for _ in statuses)
        return connection.execute(
            f"SELECT * FROM sf_models WHERE status IN ({marks}) ORDER BY sort_order, id", statuses
        ).fetchall()
    return connection.execute("SELECT * FROM sf_models ORDER BY sort_order, id").fetchall()


def get_model(connection, model_id: str) -> Any:
    row = connection.execute("SELECT * FROM sf_models WHERE id=?", (model_id,)).fetchone()
    if row is None:
        raise ApiError(404, "MODEL_NOT_FOUND", f"模型目录里没有 {model_id}")
    return row


def _model_fields(payload: dict[str, Any], *, creating: bool) -> dict[str, Any]:
    fields: dict[str, Any] = {}
    if creating or "id" in payload:
        model_id = _text(payload.get("id"), "id", required=creating)
        if model_id and not ID_PATTERN.match(model_id):
            raise ApiError(422, "MODEL_ID_INVALID", "模型 ID 只能包含小写字母、数字、点、下划线与连字符，且需以字母或数字开头")
        anonymity.assert_public_identity(model_id, "模型 ID")
        fields["id"] = model_id
    if creating or "display_name" in payload:
        display_name = _text(payload.get("display_name"), "display_name", required=creating, limit=DISPLAY_NAME_MAX)
        anonymity.assert_public_identity(display_name, "展示名称")
        fields["display_name"] = display_name
    for name in ("family", "vendor", "version", "release_date", "summary"):
        if creating or name in payload:
            fields[name] = _text(payload.get(name), name, limit=DESCRIPTION_MAX)
    anonymity.assert_public_identity(fields.get("version"), "对外版本")
    if creating and not fields.get("version"):
        raise ApiError(422, "FIELD_REQUIRED", "version 不能为空：对外版本号是身份治理的一部分")
    if "release_stage" in payload or creating:
        stage = _text(payload.get("release_stage") or "ga", "release_stage")
        if stage not in STAGES:
            raise ApiError(422, "FIELD_VALUE", f"release_stage 只能是 {'/'.join(STAGES)}")
        fields["release_stage"] = stage
    if "context_window" in payload or creating:
        fields["context_window"] = _int(payload.get("context_window"), "context_window", minimum=1024, default=32768)
    if "max_output" in payload or creating:
        fields["max_output"] = _int(payload.get("max_output"), "max_output", minimum=128, default=4096)
    for name in ("capabilities", "highlights", "tier_ids"):
        if name in payload or creating:
            fields[name] = _list(payload.get(name), name)
    if "status" in payload:
        status = _text(payload.get("status"), "status")
        if status not in STATUSES:
            raise ApiError(422, "FIELD_VALUE", f"status 只能是 {'/'.join(STATUSES)}")
        fields["status"] = status
    if "sort_order" in payload or creating:
        fields["sort_order"] = _int(payload.get("sort_order"), "sort_order", minimum=0, default=100)
    pricing = payload.get("pricing") if isinstance(payload.get("pricing"), dict) else {}
    for key, column in (
        ("input_micros_per_mtok", "price_input_micros_per_mtok"),
        ("output_micros_per_mtok", "price_output_micros_per_mtok"),
        ("cached_input_micros_per_mtok", "price_cached_input_micros_per_mtok"),
    ):
        if key in pricing or key in payload or creating:
            fields[column] = _int(pricing.get(key, payload.get(key)), key, minimum=0, default=0)
    return fields


def create_model(connection, payload: dict[str, Any], actor: str) -> dict[str, Any]:
    fields = _model_fields(payload, creating=True)
    at = now_ms()
    if connection.execute("SELECT 1 FROM sf_models WHERE id=?", (fields["id"],)).fetchone():
        raise ApiError(409, "MODEL_EXISTS", f"模型 {fields['id']} 已存在")
    connection.execute(
        """INSERT INTO sf_models
        (id,display_name,family,vendor,version,release_stage,release_date,context_window,max_output,
         capabilities_json,summary,highlights_json,tier_ids_json,status,sort_order,
         price_input_micros_per_mtok,price_output_micros_per_mtok,
         price_cached_input_micros_per_mtok,currency,created_at_ms,updated_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?, 'CNY',?,?)""",
        (fields["id"], fields["display_name"], fields.get("family", ""),
         fields.get("vendor") or "Marguerite", fields.get("version", ""),
         fields.get("release_stage", "ga"), fields.get("release_date", ""),
         fields.get("context_window", 32768), fields.get("max_output", 4096),
         json.dumps(fields.get("capabilities", []), ensure_ascii=False),
         fields.get("summary", ""),
         json.dumps(fields.get("highlights", []), ensure_ascii=False),
         json.dumps(fields.get("tier_ids", []), ensure_ascii=False),
         fields.get("status", "draft"), fields.get("sort_order", 100),
         fields.get("price_input_micros_per_mtok", 0),
         fields.get("price_output_micros_per_mtok", 0),
         fields.get("price_cached_input_micros_per_mtok", 0), at, at),
    )
    audit(connection, actor, "model.create", fields["id"], fields)
    return model_view(get_model(connection, fields["id"]))


MODEL_COLUMNS = {
    "display_name": "display_name", "family": "family", "vendor": "vendor", "version": "version",
    "release_stage": "release_stage", "release_date": "release_date",
    "context_window": "context_window", "max_output": "max_output", "summary": "summary",
    "status": "status", "sort_order": "sort_order",
    "capabilities": "capabilities_json", "highlights": "highlights_json", "tier_ids": "tier_ids_json",
    "price_input_micros_per_mtok": "price_input_micros_per_mtok",
    "price_output_micros_per_mtok": "price_output_micros_per_mtok",
    "price_cached_input_micros_per_mtok": "price_cached_input_micros_per_mtok",
}


def update_model(connection, model_id: str, payload: dict[str, Any], actor: str) -> dict[str, Any]:
    row = get_model(connection, model_id)
    fields = _model_fields(payload, creating=False)
    fields.pop("id", None)
    assignments: list[str] = []
    params: list[Any] = []
    for key, value in fields.items():
        column = MODEL_COLUMNS[key]
        if key in {"capabilities", "highlights", "tier_ids"}:
            value = json.dumps(value, ensure_ascii=False)
        assignments.append(f"{column}=?")
        params.append(value)
    if not assignments:
        return model_view(row)
    assignments.append("updated_at_ms=?")
    params.extend([now_ms(), model_id])
    connection.execute(f"UPDATE sf_models SET {', '.join(assignments)} WHERE id=?", params)
    audit(connection, actor, "model.update", model_id, {k: v for k, v in payload.items() if k != "id"})
    return model_view(get_model(connection, model_id))


def set_model_status(connection, model_id: str, status: str, actor: str) -> dict[str, Any]:
    get_model(connection, model_id)
    if status not in STATUSES:
        raise ApiError(422, "FIELD_VALUE", f"status 只能是 {'/'.join(STATUSES)}")
    connection.execute("UPDATE sf_models SET status=?,updated_at_ms=? WHERE id=?", (status, now_ms(), model_id))
    audit(connection, actor, "model.status", model_id, {"status": status})
    return model_view(get_model(connection, model_id))


def add_alias(connection, model_id: str, alias: str, note: str, actor: str) -> dict[str, Any]:
    get_model(connection, model_id)
    alias = _text(alias, "alias", required=True, limit=CODE_MAX)
    if not ID_PATTERN.match(alias):
        raise ApiError(422, "ALIAS_INVALID", "别名只能包含小写字母、数字、点、下划线与连字符")
    if connection.execute("SELECT 1 FROM sf_models WHERE id=?", (alias,)).fetchone():
        raise ApiError(409, "ALIAS_CONFLICT", f"{alias} 已是正式模型 ID，不能再做别名")
    connection.execute(
        "INSERT OR REPLACE INTO sf_model_aliases(alias,model_id,note,created_at_ms) VALUES(?,?,?,?)",
        (alias, model_id, note[:200], now_ms()),
    )
    audit(connection, actor, "model.alias.add", f"{model_id}:{alias}", {"note": note[:200]})
    return {"alias": alias, "model_id": model_id, "note": note[:200]}


def remove_alias(connection, alias: str, actor: str) -> dict[str, Any]:
    row = connection.execute("SELECT * FROM sf_model_aliases WHERE alias=?", (alias,)).fetchone()
    if row is None:
        raise ApiError(404, "ALIAS_NOT_FOUND", f"别名 {alias} 不存在")
    connection.execute("DELETE FROM sf_model_aliases WHERE alias=?", (alias,))
    audit(connection, actor, "model.alias.remove", alias, {"model_id": row["model_id"]})
    return {"alias": alias, "removed": True}


def resolve_alias(connection, name: str) -> tuple[str, bool]:
    """返回 (对外模型 ID, 是否命中别名)。别名只改路由，不改对外身份。"""
    normalized = str(name or "").strip()
    if not normalized:
        return normalized, False
    row = connection.execute(
        "SELECT model_id FROM sf_model_aliases WHERE alias=?", (normalized,)
    ).fetchone()
    if row is None:
        return normalized, False
    return str(row["model_id"]), True


def price_override(connection, model_id: str) -> dict[str, Any] | None:
    """目录价格 > 0 时覆盖渠道计价；全 0 表示沿用渠道配置。"""
    row = connection.execute(
        """SELECT currency,price_input_micros_per_mtok,price_output_micros_per_mtok,
                  price_cached_input_micros_per_mtok FROM sf_models WHERE id=?""",
        (model_id,),
    ).fetchone()
    if row is None:
        return None
    values = (
        int(row["price_input_micros_per_mtok"]),
        int(row["price_output_micros_per_mtok"]),
        int(row["price_cached_input_micros_per_mtok"]),
    )
    if not any(values):
        return None
    return {
        "currency": row["currency"],
        "input_micros_per_mtok": values[0],
        "output_micros_per_mtok": values[1],
        "cached_input_micros_per_mtok": values[2],
    }


def public_version(connection, model_id: str) -> str:
    """对外版本号以目录为准；目录缺条目时才回退渠道版本。"""
    row = connection.execute("SELECT version FROM sf_models WHERE id=?", (model_id,)).fetchone()
    return str(row["version"]).strip() if row and row["version"] else ""


def published_cards(connection) -> dict[str, dict[str, Any]]:
    rows = list_models(connection, statuses=("published",))
    return {row["id"]: public_model_card(row) for row in rows}


def sync_from_channels(connection, actor: str) -> dict[str, Any]:
    """把渠道里已声明的模型同步成目录草稿；已有的不动，避免覆盖运营文案。"""
    from app.gateway import store as gw_store  # 延迟导入，避免循环

    created: list[str] = []
    seen: set[str] = set()
    for channel in gw_store.list_channels(connection, include_disabled=False):
        for model in channel["models"]:
            public_id = str(model["public_id"])
            if public_id in seen:
                continue
            seen.add(public_id)
            if connection.execute("SELECT 1 FROM sf_models WHERE id=?", (public_id,)).fetchone():
                continue
            capabilities = list((model.get("capabilities") or {}).keys())
            connection.execute(
                """INSERT INTO sf_models
                (id,display_name,family,vendor,version,release_stage,release_date,context_window,
                 max_output,capabilities_json,summary,highlights_json,tier_ids_json,status,sort_order,
                 price_input_micros_per_mtok,price_output_micros_per_mtok,
                 price_cached_input_micros_per_mtok,currency,created_at_ms,updated_at_ms)
                VALUES(?,?,?,'Marguerite',?,'preview','',?,?,?,'', '[]','[]','draft',500,0,0,0,'CNY',?,?)""",
                (public_id, public_id, "", str(model.get("version") or "v1"),
                 int((model.get("capabilities") or {}).get("context_window") or 32768),
                 int((model.get("capabilities") or {}).get("max_output") or 4096),
                 json.dumps(capabilities, ensure_ascii=False), now_ms(), now_ms()),
            )
            created.append(public_id)
    if created:
        audit(connection, actor, "model.sync", "channels", {"created": created})
    return {"created": created, "scanned": len(seen)}


# ---------------------------------------------------------------- 订阅与权益
# 旧 sf_rights 已退出公开响应；它的归宿在 mt_legacy_rights_map（见迁移 006）。


# 订阅档唯一真源：``mt_plans``（价格/额度/权益）+ ``license_tiers``（按 tier_id 关联的
# RPM、并发、模型白名单、密钥上限）。``sf_plans`` 不再被读写，保留表只为回滚。
# 官网 pro.js 用 'free'/'enterprise' 决定下载/联系销售 CTA，因此下面把 tier_id 投影成
# 稳定 slug；真源编码通过 ``plan_code`` 单独返回，前后端不再各自维护一套价格。
LEGACY_CODE_BY_TIER = {
    "personal_noncommercial": "free",
    "personal_commercial": "creator",
    "professional": "pro",
    "small_organization": "studio",
    "enterprise": "enterprise",
}
# 对外名称同样是投影：mt_plans.name 是内部口径（如「免费（BYOK）」「…（沙箱）」），
# 不能出现在公开目录里；价格/额度/权益仍然来自同一份 mt_plans。
PUBLIC_NAME_BY_TIER = {
    "personal_noncommercial": "免费版",
    "personal_commercial": "Creator",
    "professional": "Pro",
    "small_organization": "Studio",
    "enterprise": "Enterprise",
}
PUBLIC_TAGLINE_BY_TIER = {
    "personal_noncommercial": "本地优先，自带模型密钥",
    "personal_commercial": "个人商用与云端推理入门",
    "professional": "更高额度、并发与私有资产",
    "small_organization": "团队额度与组织资产（候补）",
    "enterprise": "专属通道、合同配额与治理",
}
PUBLIC_BADGE_BY_TIER = {
    "personal_noncommercial": "",
    "personal_commercial": "推荐",
    "professional": "进阶",
    "small_organization": "候补",
    "enterprise": "合同",
}
PLAN_WRITE_FIELDS = {
    "name", "price_minor", "monthly_price_minor", "token_quota", "quota_period", "active",
    "features", "rights", "rpm", "concurrency", "key_limit", "model_ids",
}


def _canonical_plans(connection, *, active_only: bool = True):
    where = "WHERE p.active=1" if active_only else ""
    try:
        return connection.execute(
            f"""SELECT p.*,t.rpm AS tier_rpm,t.max_concurrency AS tier_concurrency,
            t.allowed_models_json AS tier_models_json,t.key_limit AS tier_key_limit,
            t.max_members AS tier_max_members,t.sort_order AS tier_sort_order,
            t.scope AS tier_scope,t.price_cents AS tier_price_cents,
            t.feature_keys_json AS tier_feature_keys_json,
            t.feature_denied_json AS tier_feature_denied_json
            FROM mt_plans p LEFT JOIN license_tiers t ON t.id=p.tier_id
            {where} ORDER BY t.sort_order,p.code"""
        ).fetchall()
    except Exception as exc:  # noqa: BLE001 - 真源不可读必须显式失败，不能退回旧表
        raise ApiError(500, "PLAN_SOURCE_UNAVAILABLE", "mt_plans 不可读，无法提供订阅档") from exc


FEATURE_SOURCE = "license_tiers.feature_keys_json"


def _feature_catalog(connection) -> list[dict[str, Any]]:
    rows = connection.execute(
        "SELECT key,name,category,description,default_enabled,always_disabled FROM mt_feature_catalog "
        "ORDER BY category,key"
    ).fetchall()
    return [
        {**dict(row), "default_enabled": bool(row["default_enabled"]),
         "always_disabled": bool(row["always_disabled"])}
        for row in rows
    ]


def feature_catalog(connection) -> list[dict[str, Any]]:
    """公开的能力字典：键、中文名、分类与说明。前端按 key 关联计划权益。"""
    return _feature_catalog(connection)


def _legacy_rights_map(connection) -> list[dict[str, Any]]:
    rows = connection.execute(
        "SELECT legacy_key,legacy_name,legacy_category,replacement_key,status,note "
        "FROM mt_legacy_rights_map ORDER BY legacy_category,legacy_key"
    ).fetchall()
    return [dict(row) for row in rows]


def plan_view(row: Any) -> dict[str, Any]:
    keys = row.keys()
    tier_id = row["tier_id"] if "tier_id" in keys else None
    tier_scope = row["tier_scope"] if "tier_scope" in keys else None
    tier_price_cents = row["tier_price_cents"] if "tier_price_cents" in keys else None
    # 权益只看授权档；mt_plans.features_json 是缓存，读路径不依赖它。
    features = _loads(row["tier_feature_keys_json"], []) if "tier_feature_keys_json" in keys else []
    monthly_minor = int(row["price_minor"])
    # 自助购买只开放个人付费档；团队/企业档是候补与合同入口，不能生成自助订单。
    # 企业 price_cents=null 表示合同价待定，绝不能按 0 元卖出。
    purchase_enabled = bool(
        tier_scope == "individual"
        and tier_price_cents is not None
        and int(tier_price_cents) > 0
        and monthly_minor > 0
    )
    return {
        # code 是官网兼容 slug；plan_code 才是 mt_plans 真源编码。
        "code": LEGACY_CODE_BY_TIER.get(tier_id, row["code"]),
        "plan_code": row["code"],
        "tier_id": tier_id,
        "name": PUBLIC_NAME_BY_TIER.get(tier_id, row["name"]),
        "tagline": PUBLIC_TAGLINE_BY_TIER.get(tier_id, ""),
        "price": {"currency": row["currency"],
                  "monthly_minor": monthly_minor,
                  "yearly_minor": 0},
        "contact_sales": tier_price_cents is None,
        "purchase_enabled": purchase_enabled,
        "token_quota": int(row["token_quota"]),
        "token_quota_unit": TOKEN_QUOTA_UNIT,
        "quota_period": row["quota_period"],
        "rpm": int(row["tier_rpm"] or NON_NEGATIVE),
        "concurrency": int(row["tier_concurrency"] or NON_NEGATIVE),
        "seats": max(MIN_QUANTITY, int(row["tier_max_members"] or MIN_QUANTITY)),
        "key_limit": (int(row["tier_key_limit"])
                      if "tier_key_limit" in keys and row["tier_key_limit"] is not None
                      else NON_NEGATIVE),
        "model_ids": _loads(row["tier_models_json"] or "[]", []),
        "features": features,
        "features_source": FEATURE_SOURCE,
        # 显式「不含」的权益：数组里没有 ≠ 漏填。
        "denied_features": (
            _loads(row["tier_feature_denied_json"], [])
            if "tier_feature_denied_json" in keys else []
        ),
        "rights": features,
        "badge": PUBLIC_BADGE_BY_TIER.get(tier_id, ""),
        "highlight": tier_id == "personal_commercial",
        "sort_order": int(row["tier_sort_order"] or 100),
        "active": bool(row["active"]),
    }


def list_plans(connection, *, active_only: bool = True) -> list[dict[str, Any]]:
    return [plan_view(row) for row in _canonical_plans(connection, active_only=active_only)]


def get_plan(connection, code: str) -> Any:
    rows = _canonical_plans(connection, active_only=False)
    for row in rows:
        if row["code"] == code:
            return row
    raise ApiError(404, "PLAN_NOT_FOUND", f"没有该订阅档：{code}")


def update_plan(connection, code: str, payload: dict[str, Any], actor: str) -> dict[str, Any]:
    """写 ``mt_plans``（及关联 ``license_tiers``）；不再碰 ``sf_plans``。"""
    unknown = sorted(set(payload) - PLAN_WRITE_FIELDS)
    if unknown:
        raise ApiError(422, "PLAN_FIELD_UNSUPPORTED", f"不支持的档位字段：{', '.join(unknown)}")
    row = get_plan(connection, code)
    tier_id = row["tier_id"] if "tier_id" in row.keys() else None
    columns: list[str] = []
    params: list[Any] = []
    if "name" in payload:
        name = str(payload["name"]).strip()
        if not name or len(name) > 120:
            raise ApiError(422, "PLAN_NAME_INVALID", "档位名称需为 1–120 字")
        columns.append("name=?")
        params.append(name)
    if "price_minor" in payload or "monthly_price_minor" in payload:
        columns.append("price_minor=?")
        params.append(_int(payload.get("price_minor", payload.get("monthly_price_minor")),
                           "price_minor", minimum=0))
    if "token_quota" in payload:
        quota = _int(payload["token_quota"], "token_quota", minimum=0)
        columns.extend(["token_quota=?", "token_soft_limit=?", "token_hard_limit=?"])
        params.extend([quota, int(quota * SOFT_LIMIT_RATIO), quota])
    if "quota_period" in payload:
        period = str(payload["quota_period"])
        if period not in {"day", "week", "month"}:
            raise ApiError(422, "PLAN_QUOTA_PERIOD_INVALID", "额度周期只能是 day/week/month")
        columns.append("quota_period=?")
        params.append(period)
    if "active" in payload:
        columns.append("active=?")
        params.append(bool(payload["active"]))
    features = payload.get("features", payload.get("rights"))
    if features is not None:
        chosen = _list(features, "features")
        for key in chosen:
            if connection.execute("SELECT 1 FROM mt_feature_catalog WHERE key=?", (key,)).fetchone() is None:
                raise ApiError(404, "FEATURE_NOT_FOUND", f"能力未登记：{key}")
        if not tier_id:
            raise ApiError(422, "PLAN_TIER_MISSING", "该档位没有关联授权档，权益必须写在授权档上")
        # 权益真源是授权档；统一入口写档位，再把 mt_plans 的缓存列同步过来。
        set_tier_features(connection, tier_id, chosen)
        # 升档不能掉能力：写坏阶梯直接拒绝，并指出缺哪一条。
        assert_tier_monotonic(connection)
    tier_columns: list[str] = []
    tier_params: list[Any] = []
    for key, column in (("rpm", "rpm"), ("concurrency", "max_concurrency")):
        if key in payload:
            tier_columns.append(f"{column}=?")
            tier_params.append(_int(payload[key], key, minimum=0))
    if "key_limit" in payload:
        tier_columns.append("key_limit=?")
        tier_params.append(_int(payload["key_limit"], "key_limit", minimum=KEY_LIMIT_UNLIMITED))
    if "model_ids" in payload:
        tier_columns.append("allowed_models_json=?")
        tier_params.append(json.dumps(_list(payload["model_ids"], "model_ids"), ensure_ascii=False))
    if (tier_columns or tier_params) and not tier_id:
        raise ApiError(422, "PLAN_TIER_MISSING", "该档位没有关联授权档，无法写入 RPM/并发/模型白名单")
    if not columns and not tier_columns:
        # 权益已写在档位上；必须重读，不能用更新前的 row。
        return plan_view(get_plan(connection, code))
    at = now_ms()
    if columns:
        columns.append("updated_at_ms=?")
        connection.execute(
            f"UPDATE mt_plans SET {', '.join(columns)} WHERE code=?", (*params, at, code),
        )
    if tier_columns:
        connection.execute(
            f"UPDATE license_tiers SET {', '.join(tier_columns)} WHERE id=?",
            (*tier_params, tier_id),
        )
    # 价格同源：计划价写成功后，档位展示价跟随；企业合同价（null）不补 0。
    if tier_id and ("price_minor" in payload or "monthly_price_minor" in payload):
        new_price = _int(payload.get("price_minor", payload.get("monthly_price_minor")),
                         "price_minor", minimum=0)
        tier_row = connection.execute(
            "SELECT price_cents FROM license_tiers WHERE id=?", (tier_id,)
        ).fetchone()
        if tier_row is not None and tier_row["price_cents"] is not None:
            connection.execute(
                "UPDATE license_tiers SET price_cents=? WHERE id=?", (new_price, tier_id)
            )
    audit(connection, actor, "plan.update", code,
          {k: v for k, v in payload.items() if k != "code"})
    return plan_view(get_plan(connection, code))


# ---------------------------------------------------------------- Token 商品
def pack_view(row: Any) -> dict[str, Any]:
    total = int(row["tokens"]) + int(row["bonus_tokens"])
    price = int(row["price_minor"])
    # 单价 = 总价（分）÷ 总 token × 1e6 token × 1e4（分→微元）
    unit = int(round(price * 10_000_000_000 / total)) if total and price else 0
    return {
        "id": row["id"],
        "name": row["name"],
        "subtitle": row["subtitle"],
        "tokens": int(row["tokens"]),
        "bonus_tokens": int(row["bonus_tokens"]),
        "total_tokens": total,
        "price_minor": price,
        "currency": row["currency"],
        "unit_price_micros_per_mtok": unit,
        "validity_days": int(row["validity_days"]),
        "scope": row["scope"],
        "badge": row["badge"],
        "perks": _loads(row["perks_json"], []),
        "active": bool(row["active"]),
        "sort_order": int(row["sort_order"]),
    }


def list_packs(connection, *, active_only: bool = True) -> list[dict[str, Any]]:
    sql = "SELECT * FROM sf_token_packs" + (" WHERE active=1" if active_only else "") + " ORDER BY sort_order, id"
    return [pack_view(row) for row in connection.execute(sql).fetchall()]


def get_pack(connection, pack_id: str) -> Any:
    row = connection.execute("SELECT * FROM sf_token_packs WHERE id=?", (pack_id,)).fetchone()
    if row is None:
        raise ApiError(404, "PACK_NOT_FOUND", f"没有该 Token 商品：{pack_id}")
    return row


def _pack_fields(payload: dict[str, Any], creating: bool) -> dict[str, Any]:
    fields: dict[str, Any] = {}
    if creating or "id" in payload:
        pack_id = _text(payload.get("id"), "id", required=creating, limit=CODE_MAX)
        if pack_id and not ID_PATTERN.match(pack_id):
            raise ApiError(422, "PACK_ID_INVALID", "商品 ID 只能包含小写字母、数字、点、下划线与连字符")
        fields["id"] = pack_id
    for name in ("name", "subtitle", "badge"):
        if creating or name in payload:
            fields[name] = _text(payload.get(name), name, required=creating and name == "name", limit=NAME_MAX)
    for name, minimum, default in (
        ("tokens", MIN_QUANTITY, DEFAULT_TOKENS), ("bonus_tokens", NON_NEGATIVE, NON_NEGATIVE), ("price_minor", NON_NEGATIVE, NON_NEGATIVE),
        ("validity_days", MIN_QUANTITY, DEFAULT_VALIDITY_DAYS), ("sort_order", NON_NEGATIVE, DEFAULT_SORT_ORDER),
    ):
        if creating or name in payload:
            fields[name] = _int(payload.get(name), name, minimum=minimum, default=default)
    if creating or "scope" in payload:
        scope = _text(payload.get("scope") or "individual", "scope")
        if scope not in {"individual", "organization", "all"}:
            raise ApiError(422, "FIELD_VALUE", "scope 只能是 individual/organization/all")
        fields["scope"] = scope
    if creating or "perks" in payload:
        fields["perks"] = _list(payload.get("perks"), "perks")
    if "active" in payload:
        fields["active"] = 1 if payload["active"] else 0
    return fields


def create_pack(connection, payload: dict[str, Any], actor: str) -> dict[str, Any]:
    fields = _pack_fields(payload, creating=True)
    at = now_ms()
    if connection.execute("SELECT 1 FROM sf_token_packs WHERE id=?", (fields["id"],)).fetchone():
        raise ApiError(409, "PACK_EXISTS", f"商品 {fields['id']} 已存在")
    connection.execute(
        """INSERT INTO sf_token_packs
        (id,name,subtitle,tokens,bonus_tokens,price_minor,currency,validity_days,scope,badge,
         perks_json,active,sort_order,created_at_ms,updated_at_ms)
        VALUES(?,?,?,?,?,?,'CNY',?,?,?,?,?,?,?,?)""",
        (fields["id"], fields.get("name", ""), fields.get("subtitle", ""), fields.get("tokens", 0),
         fields.get("bonus_tokens", 0), fields.get("price_minor", 0), fields.get("validity_days", 365),
         fields.get("scope", "individual"), fields.get("badge", ""),
         json.dumps(fields.get("perks", []), ensure_ascii=False), fields.get("active", 1),
         fields.get("sort_order", 100), at, at),
    )
    audit(connection, actor, "pack.create", fields["id"], fields)
    return pack_view(get_pack(connection, fields["id"]))


def update_pack(connection, pack_id: str, payload: dict[str, Any], actor: str) -> dict[str, Any]:
    get_pack(connection, pack_id)
    fields = _pack_fields(payload, creating=False)
    fields.pop("id", None)
    columns: list[str] = []
    params: list[Any] = []
    for key, value in fields.items():
        if key == "perks":
            columns.append("perks_json=?")
            params.append(json.dumps(value, ensure_ascii=False))
            continue
        columns.append(f"{key}=?")
        params.append(value)
    if not columns:
        return pack_view(get_pack(connection, pack_id))
    columns.append("updated_at_ms=?")
    params.extend([now_ms(), pack_id])
    connection.execute(f"UPDATE sf_token_packs SET {', '.join(columns)} WHERE id=?", params)
    audit(connection, actor, "pack.update", pack_id, {k: v for k, v in payload.items() if k != "id"})
    return pack_view(get_pack(connection, pack_id))


def list_orders(connection, *, org_id: str | None = None, limit: int = PAGE_LIMIT_DEFAULT) -> list[dict[str, Any]]:
    if org_id:
        rows = connection.execute(
            "SELECT * FROM sf_pack_orders WHERE org_id=? ORDER BY created_at_ms DESC LIMIT ?",
            (org_id, max(MIN_QUANTITY, min(limit, PAGE_LIMIT_MAX))),
        ).fetchall()
    else:
        rows = connection.execute(
            "SELECT * FROM sf_pack_orders ORDER BY created_at_ms DESC LIMIT ?",
            (max(MIN_QUANTITY, min(limit, PAGE_LIMIT_MAX)),),
        ).fetchall()
    return [
        {
            "id": row["id"], "org_id": row["org_id"], "pack_id": row["pack_id"],
            "tokens": int(row["tokens"]), "bonus_tokens": int(row["bonus_tokens"]),
            "price_minor": int(row["price_minor"]), "currency": row["currency"],
            "status": row["status"], "issued_by": row["issued_by"], "note": row["note"],
            "created_at_ms": int(row["created_at_ms"]),
        }
        for row in rows
    ]


def issue_pack(connection, *, org_id: str, pack_id: str, actor: str,
               idempotency_key: str = "", note: str = "") -> dict[str, Any]:
    """把额度包发进组织当前计费周期的 token 余额；同一幂等键只发一次。"""
    pack = get_pack(connection, pack_id)
    if not int(pack["active"]):
        raise ApiError(409, "PACK_INACTIVE", "该商品已下架")
    org = connection.execute("SELECT 1 FROM mt_orgs WHERE id=?", (org_id,)).fetchone()
    if org is None:
        raise ApiError(404, "ORG_NOT_FOUND", f"组织不存在：{org_id}")
    key = (idempotency_key or "").strip() or f"pack-{uuid.uuid4().hex}"
    at = now_ms()
    existing = connection.execute(
        "SELECT * FROM sf_pack_orders WHERE idempotency_key=?", (key,)
    ).fetchone()
    if existing is not None:
        current = connection.execute(
            """SELECT granted,consumed,period_start_ms FROM mt_quota_balances
            WHERE org_id=? AND unit='token' AND period_start_ms<=? AND period_end_ms>?
            ORDER BY period_start_ms DESC LIMIT 1""",
            (org_id, at, at),
        ).fetchone()
        return {
            "order": {
                "id": existing["id"], "org_id": existing["org_id"], "pack_id": existing["pack_id"],
                "tokens": int(existing["tokens"]), "bonus_tokens": int(existing["bonus_tokens"]),
                "price_minor": int(existing["price_minor"]), "status": existing["status"],
                "created_at_ms": int(existing["created_at_ms"]),
            },
            "quota": {
                "granted": int(current["granted"]) if current else 0,
                "consumed": int(current["consumed"]) if current else 0,
                "period_start_ms": int(current["period_start_ms"]) if current else 0,
            },
            "duplicate": True,
        }

    balance = connection.execute(
        """SELECT * FROM mt_quota_balances
        WHERE org_id=? AND unit='token' AND period_start_ms<=? AND period_end_ms>?
        ORDER BY period_start_ms DESC LIMIT 1""",
        (org_id, at, at),
    ).fetchone()
    if balance is None:
        raise ApiError(409, "QUOTA_PERIOD_MISSING",
                       "该组织当前没有计费周期：请先在「客户与余额」里开通订阅或初始化额度，再发放额度包")

    order_id = f"spo_{new_id()[:20]}"
    total = int(pack["tokens"]) + int(pack["bonus_tokens"])
    connection.execute(
        """INSERT INTO sf_pack_orders
        (id,org_id,pack_id,tokens,bonus_tokens,price_minor,currency,status,idempotency_key,
         issued_by,note,created_at_ms)
        VALUES(?,?,?,?,?,?,?,'issued',?,?,?,?)""",
        (order_id, org_id, pack_id, int(pack["tokens"]), int(pack["bonus_tokens"]),
         int(pack["price_minor"]), pack["currency"], key, actor, note[:300], at),
    )
    connection.execute(
        """INSERT INTO mt_quota_ledger
        (id,org_id,unit,period_start_ms,reason,source_type,source_id,
         granted_delta,consumed_delta,delta,created_at_ms)
        VALUES(?,?,'token',?,'grant','admin',?,?,0,?,?)""",
        (new_id(), org_id, int(balance["period_start_ms"]), order_id, total, total, at),
    )
    granted = int(balance["granted"]) + total
    hard_limit = max(int(balance["hard_limit"]), granted)
    connection.execute(
        """UPDATE mt_quota_balances SET granted=?,hard_limit=?,updated_at_ms=?
        WHERE org_id=? AND unit='token' AND period_start_ms=?""",
        (granted, hard_limit, at, org_id, int(balance["period_start_ms"])),
    )
    audit(connection, actor, "pack.issue", f"{org_id}:{pack_id}",
          {"order": order_id, "tokens": total, "price_minor": int(pack["price_minor"])})
    return {
        "order": {
            "id": order_id, "org_id": org_id, "pack_id": pack_id,
            "tokens": int(pack["tokens"]), "bonus_tokens": int(pack["bonus_tokens"]),
            "price_minor": int(pack["price_minor"]), "status": "issued", "created_at_ms": at,
        },
        "quota": {"granted": granted, "consumed": int(balance["consumed"]),
                  "period_start_ms": int(balance["period_start_ms"])},
        "duplicate": False,
    }


# ---------------------------------------------------------------- 对外聚合
def public_catalog(connection, *, available_ids: set[str] | None = None) -> dict[str, Any]:
    available = available_ids if available_ids is not None else set()
    models = [
        public_model_card(row, available=(row["id"] in available))
        for row in list_models(connection, statuses=("published",))
    ]
    return {
        "vendor": {"name": "Marguerite", "cloud": "Marguerite Inference Cloud",
                   "region": "cn-east", "updated_at_ms": now_ms()},
        "models": models,
        # 公开目录只发布品牌订阅档（挂 license_tiers 的五档）；注册即授的 $0 试用
        # 等内部计划（tier_id 为 NULL）不进公开目录——官网矩阵与升档阶梯都按
        # 品牌五档组织（tests/test_commerce_store.py 的 brand-only 契约）。
        # 后台 list_plans / get_plan 不受此过滤影响，试用计划仍可内部授额。
        "plans": [plan for plan in list_plans(connection) if plan.get("tier_id") is not None],
        "packs": list_packs(connection),
        # 官网按 key 关联计划里的 features；名称/分类只在这里给一份，不再让前端显示原始键名。
        "feature_catalog": _feature_catalog(connection),
        "legacy_rights_map": _legacy_rights_map(connection),
    }


def overview(connection) -> dict[str, Any]:
    def count(sql: str, params: tuple = ()) -> int:
        row = connection.execute(sql, params).fetchone()
        return int(row[0]) if row else 0

    revenue = connection.execute(
        "SELECT COALESCE(SUM(price_minor),0) AS total FROM sf_pack_orders WHERE status='issued'"
    ).fetchone()
    tokens = connection.execute(
        "SELECT COALESCE(SUM(tokens+bonus_tokens),0) AS total FROM sf_pack_orders WHERE status='issued'"
    ).fetchone()
    return {
        "models_published": count("SELECT COUNT(*) FROM sf_models WHERE status='published'"),
        "models_total": count("SELECT COUNT(*) FROM sf_models"),
        "plans_active": count("SELECT COUNT(*) FROM mt_plans WHERE active=1"),
        "packs_active": count("SELECT COUNT(*) FROM sf_token_packs WHERE active=1"),
        "orders": count("SELECT COUNT(*) FROM sf_pack_orders"),
        "revenue_minor": int(revenue["total"] if revenue else 0),
        "tokens_issued": int(tokens["total"] if tokens else 0),
    }
