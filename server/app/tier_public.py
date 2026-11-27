"""公开档位权益快照。

`/api/license-tiers` 是官网 `website/pricing.js` 的唯一数据源。该文件按以下
键名读取 7 项权益，键名不得改动：

* ``token_quota``（含额度，来自 ``mt_plans``）
* ``rpm`` / ``max_concurrency`` / ``key_limit``（``license_tiers``）
* ``allowed_models`` / ``asset_visibility``（``license_tiers`` 的 JSON 列）
* ``channel_scope``（``license_tiers``）

这里只做组装与校验：任何字段缺失、JSON 损坏或回读不一致都直接抛错，
不补默认值，也不把 ``null`` 变成 0。
"""
from __future__ import annotations

import json

from app.errors import ApiError
from app.multitenant.quota import TOKEN_QUOTA_UNIT
from app.storage import READONLY_NOTE, tier_dict

ENTITLEMENT_KEYS = (
    "token_quota",
    "rpm",
    "max_concurrency",
    "allowed_models",
    "asset_visibility",
    "channel_scope",
    "key_limit",
)
INT_KEYS = ("token_quota", "rpm", "max_concurrency", "key_limit")
LIST_KEYS = ("allowed_models", "asset_visibility")
CHANNEL_SCOPES = {"none", "shared", "dedicated"}

# 导出物键名：官网生成器 scripts/gen-website-tiers.py 认 `quota`，接口认 `token_quota`；
# 两者必须来自同一处组装逻辑（public_tiers），只是键名投影不同。
EXPORT_FIELD_KEYS = (
    "quota", "rpm", "max_concurrency", "allowed_models",
    "asset_visibility", "channel_scope", "key_limit",
)
API_KEY_BY_EXPORT = {"quota": "token_quota"}


def _decode_list(tier_id: str, column: str, raw) -> list:
    try:
        value = json.loads(raw)
    except (TypeError, ValueError) as exc:
        raise ApiError(500, "TIER_ENTITLEMENT_INVALID", f"档位 {tier_id} 的 {column} 不是合法 JSON") from exc
    if not isinstance(value, list):
        raise ApiError(500, "TIER_ENTITLEMENT_INVALID", f"档位 {tier_id} 的 {column} 必须是数组")
    return value


def _plan_by_tier(connection) -> dict:
    try:
        rows = connection.execute(
            """SELECT code,tier_id,token_quota FROM mt_plans
            WHERE tier_id IS NOT NULL AND active=1 ORDER BY price_minor ASC, code"""
        ).fetchall()
    except Exception as exc:  # 表缺失也要显式失败，不能静默当成 0 额度
        raise ApiError(500, "TIER_ENTITLEMENT_MISSING", "mt_plans 不可读，无法提供含额度真值") from exc
    chosen: dict = {}
    for row in rows:
        chosen.setdefault(row["tier_id"], row)
    return chosen


def _validate(tier: dict) -> None:
    missing = [key for key in ENTITLEMENT_KEYS if key not in tier]
    if missing:
        raise ApiError(500, "TIER_ENTITLEMENT_MISSING", f"档位权益缺字段：{', '.join(missing)}")
    for key in INT_KEYS:
        if not isinstance(tier[key], int) or isinstance(tier[key], bool):
            raise ApiError(500, "TIER_ENTITLEMENT_INVALID", f"档位 {tier['id']} 的 {key} 必须是整数")
    for key in LIST_KEYS:
        if not isinstance(tier[key], list):
            raise ApiError(500, "TIER_ENTITLEMENT_INVALID", f"档位 {tier['id']} 的 {key} 必须是数组")
    if tier["channel_scope"] not in CHANNEL_SCOPES:
        raise ApiError(500, "TIER_ENTITLEMENT_INVALID", f"档位 {tier['id']} 的 channel_scope 非法")


def _assert_readback(connection, tier: dict) -> None:
    row = connection.execute(
        """SELECT price_cents,rpm,max_concurrency,allowed_models_json,asset_visibility_json,
        channel_scope,key_limit FROM license_tiers WHERE id=?""",
        (tier["id"],),
    ).fetchone()
    if row is None:
        raise ApiError(500, "TIER_ENTITLEMENT_READBACK", f"档位 {tier['id']} 回读不到")
    plan = connection.execute(
        "SELECT token_quota FROM mt_plans WHERE code=?", (tier["plan_code"],),
    ).fetchone()
    checks = {
        "price": (None if row["price_cents"] is None else row["price_cents"] / 100) == tier["price"],
        "rpm": row["rpm"] == tier["rpm"],
        "max_concurrency": row["max_concurrency"] == tier["max_concurrency"],
        "allowed_models": json.loads(row["allowed_models_json"]) == tier["allowed_models"],
        "asset_visibility": json.loads(row["asset_visibility_json"]) == tier["asset_visibility"],
        "channel_scope": row["channel_scope"] == tier["channel_scope"],
        "key_limit": row["key_limit"] == tier["key_limit"],
        "token_quota": plan is not None and plan["token_quota"] == tier["token_quota"],
    }
    bad = [key for key, ok in checks.items() if not ok]
    if bad:
        raise ApiError(500, "TIER_ENTITLEMENT_READBACK", f"档位 {tier['id']} 回读不一致：{', '.join(bad)}")


def public_tiers(connection) -> list[dict]:
    rows = connection.execute("SELECT * FROM license_tiers ORDER BY sort_order").fetchall()
    plans = _plan_by_tier(connection)
    result: list[dict] = []
    for row in rows:
        tier = tier_dict(row)
        plan = plans.get(row["id"])
        if plan is None:
            raise ApiError(500, "TIER_ENTITLEMENT_MISSING", f"档位 {row['id']} 缺少 mt_plans 含额度记录")
        tier.update({
            "plan_code": plan["code"],
            "token_quota": plan["token_quota"],
            "token_quota_unit": TOKEN_QUOTA_UNIT,
            # 团队/企业档只展示与登记；没有成员工作区前不允许自助下单。
            "purchase_enabled": bool(
                tier["scope"] == "individual" and tier["price"] is not None and tier["price"] > 0
            ),
            "rpm": row["rpm"],
            "max_concurrency": row["max_concurrency"],
            "allowed_models": _decode_list(row["id"], "allowed_models_json", row["allowed_models_json"]),
            "asset_visibility": _decode_list(row["id"], "asset_visibility_json", row["asset_visibility_json"]),
            "channel_scope": row["channel_scope"],
            "key_limit": row["key_limit"],
        })
        _validate(tier)
        _assert_readback(connection, tier)
        result.append(tier)
    return result


def export_items(connection) -> list[dict]:
    """导出物与 `/api/license-tiers` 共用同一份组装结果，只做键名投影。

    7 项权益直接取自 `public_tiers` 的返回值（其内部已做缺字段/类型/回读校验），
    导出层不重新拼一份，也不为缺失字段补 0 或空数组。
    """
    items: list[dict] = []
    for tier in public_tiers(connection):
        item = {
            "_readme": READONLY_NOTE,
            "id": tier["id"],
            "name": tier["name"],
            "price": tier["price"],
            "currency": tier["currency"],
            "scope": tier["scope"],
            "features": tier["features"],
            "feature_keys": tier["feature_keys"],
            "purchase_enabled": tier["purchase_enabled"],
            "note": tier["note"],
            "min_members": tier["min_members"],
            "max_members": tier["max_members"],
        }
        for key in EXPORT_FIELD_KEYS:
            item[key] = tier[API_KEY_BY_EXPORT.get(key, key)]
        items.append(item)
    return items
