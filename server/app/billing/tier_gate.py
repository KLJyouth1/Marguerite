"""五档权益的服务端裁决。

档位定义只存在 ``license_tiers``（官网同一份数据源）；商业计划通过
``mt_plans.tier_id`` 指向档位，不再维护第二套档位表。
"""
from __future__ import annotations

import json
import threading
from typing import Any

from app.errors import ApiError
from app.multitenant.util import now_ms

FREE_TIER = "personal_noncommercial"
TRIAL_RPM_CAP = 30

_ACTIVE: dict[str, int] = {}
_ACTIVE_LOCK = threading.Lock()

# HARDCODED-CONSTANTS
# 档位缺省：0 = 该档未配置该项，1 = 重置卡最小间隔。
NON_NEGATIVE = 0
DEFAULT_RESET_INTERVAL = 1


def _json_list(raw: Any, default: list[str]) -> list[str]:
    if raw is None:
        return list(default)
    try:
        value = json.loads(raw) if isinstance(raw, str) else raw
    except (TypeError, ValueError):
        return list(default)
    if not isinstance(value, list):
        return list(default)
    return [str(item) for item in value]


def _column(row: Any, name: str, default: Any = None) -> Any:
    try:
        keys = row.keys()
    except AttributeError:
        return default
    return row[name] if name in keys else default


def tier_view(row: Any) -> dict[str, Any]:
    return {
        "id": _column(row, "id"),
        "name": _column(row, "name"),
        "order": _column(row, "sort_order"),
        "rpm": int(_column(row, "rpm", NON_NEGATIVE) or NON_NEGATIVE),
        "max_concurrency": int(_column(row, "max_concurrency", NON_NEGATIVE) or NON_NEGATIVE),
        "allowed_models": _json_list(_column(row, "allowed_models_json", "[]"), []),
        "asset_visibility": _json_list(
            _column(row, "asset_visibility_json", '["public"]'), ["public"]
        ),
        "channel_scope": _column(row, "channel_scope", "none"),
        "wallet_mode": _column(row, "wallet_mode", "none"),
        "key_limit": int(_column(row, "key_limit", NON_NEGATIVE) or NON_NEGATIVE),
    }


def resolve_org_tier(connection, org_id: str) -> dict[str, Any]:
    """按当前有效权益解析组织档位；无权益时回退免费档，不静默放行。"""
    at = now_ms()
    row = connection.execute(
        """SELECT t.*, p.code AS plan_code, p.price_minor AS plan_price_minor,
                  p.token_quota AS plan_token_quota, p.edg_quota AS plan_edg_quota,
                  p.max_devices AS plan_max_devices,
                  p.device_limit_policy AS plan_device_limit_policy,
                  p.monthly_stars AS plan_monthly_stars,
                  p.monthly_reset_cards AS plan_monthly_reset_cards,
                  p.reset_card_period AS plan_reset_card_period,
                  p.reset_card_interval AS plan_reset_card_interval,
                  p.quota_period AS plan_quota_period,
                  e.id AS entitlement_id, e.ends_at_ms AS entitlement_ends_at_ms
        FROM mt_entitlements e
        JOIN mt_plans p ON p.code=e.plan_code
        JOIN license_tiers t ON t.id=p.tier_id
        WHERE e.org_id=? AND e.status='active' AND e.starts_at_ms<=?
          AND (e.ends_at_ms IS NULL OR e.ends_at_ms>?)
        ORDER BY e.created_at_ms DESC LIMIT 1""",
        (org_id, at, at),
    ).fetchone()
    source = "entitlement"
    if row is None:
        # 试用期同样是有效权益，不能因为没买套餐就静默回退到免费档。
        row = connection.execute(
            """SELECT t.*, p.code AS plan_code, p.price_minor AS plan_price_minor,
                      p.token_quota AS plan_token_quota, p.edg_quota AS plan_edg_quota,
                      p.max_devices AS plan_max_devices,
                      p.device_limit_policy AS plan_device_limit_policy,
                      p.monthly_stars AS plan_monthly_stars,
                      p.monthly_reset_cards AS plan_monthly_reset_cards,
                      p.reset_card_period AS plan_reset_card_period,
                      p.reset_card_interval AS plan_reset_card_interval,
                      p.quota_period AS plan_quota_period,
                      tr.id AS entitlement_id, tr.ends_at_ms AS entitlement_ends_at_ms
            FROM mt_trials tr
            JOIN mt_plans p ON p.code=tr.plan_code
            JOIN license_tiers t ON t.id=p.tier_id
            WHERE tr.org_id=? AND tr.status='active' AND tr.starts_at_ms<=?
              AND tr.ends_at_ms>?
            ORDER BY tr.created_at_ms DESC LIMIT 1""",
            (org_id, at, at),
        ).fetchone()
        source = "trial"
    if row is None:
        source = "default"
        row = connection.execute(
            "SELECT * FROM license_tiers WHERE id=?", (FREE_TIER,)
        ).fetchone()
    if row is None:
        raise ApiError(503, "TIER_NOT_CONFIGURED", "档位表未初始化，无法裁决权益")
    view = tier_view(row)
    if source == "trial" and view["rpm"] > 0:
        view["rpm"] = min(view["rpm"], TRIAL_RPM_CAP)
    view.update({
        "source": source,
        "plan_code": _column(row, "plan_code"),
        "plan_price_minor": _column(row, "plan_price_minor"),
        "plan_token_quota": _column(row, "plan_token_quota"),
        "plan_edg_quota": _column(row, "plan_edg_quota"),
        "entitlement_id": _column(row, "entitlement_id"),
        "entitlement_ends_at_ms": _column(row, "entitlement_ends_at_ms"),
        # 档位权益（2026-11-14）：设备上限与周期发卡都由 mt_plans 单个真源下发。
        "plan": {
            "code": _column(row, "plan_code"),
            "max_devices": int(_column(row, "plan_max_devices", 1) or 1),
            "device_limit_policy": _column(row, "plan_device_limit_policy", "reject") or "reject",
            "monthly_stars": int(_column(row, "plan_monthly_stars", 0) or 0),
            "monthly_reset_cards": int(_column(row, "plan_monthly_reset_cards", 0) or 0),
            "reset_card_period": _column(row, "plan_reset_card_period", "month") or "month",
            "reset_card_interval": int(_column(row, "plan_reset_card_interval", DEFAULT_RESET_INTERVAL) or DEFAULT_RESET_INTERVAL),
            "quota_period": _column(row, "plan_quota_period", "month") or "month",
        },
    })
    return view


def assert_gateway_allowed(tier: dict[str, Any]) -> None:
    if tier["channel_scope"] == "none" or tier["rpm"] <= 0:
        raise ApiError(
            403, "TIER_GATEWAY_NOT_ALLOWED",
            f"{tier['name']}档不含平台模型网关，请升级档位或使用 BYOK 直连",
        )


def assert_model_allowed(tier: dict[str, Any], model: str) -> None:
    allowed = tier["allowed_models"]
    if not allowed:
        raise ApiError(
            403, "TIER_MODEL_NOT_ALLOWED",
            f"{tier['name']}档没有平台模型额度，不能调用 {model}",
        )
    if "*" in allowed or model in allowed:
        return
    raise ApiError(
        403, "TIER_MODEL_NOT_ALLOWED",
        f"{tier['name']}档不允许模型 {model}；允许：{', '.join(allowed)}",
    )


def assert_models_subset(tier: dict[str, Any], models: list[str]) -> None:
    allowed = tier["allowed_models"]
    if not allowed:
        raise ApiError(
            403, "TIER_MODEL_NOT_ALLOWED",
            f"{tier['name']}档没有平台模型额度，不能签发网关密钥",
        )
    if "*" in allowed or not models:
        return
    denied = [item for item in models if item not in allowed]
    if denied:
        raise ApiError(
            403, "TIER_MODEL_NOT_ALLOWED",
            f"{tier['name']}档不允许模型：{', '.join(denied)}；允许：{', '.join(allowed)}",
        )


def effective_rpm(tier: dict[str, Any], requested: int) -> int:
    limit = tier["rpm"]
    if limit <= 0:
        raise ApiError(403, "TIER_GATEWAY_NOT_ALLOWED", f"{tier['name']}档不含平台模型网关")
    value = int(requested or 0)
    if value <= 0:
        return limit
    if value > limit:
        raise ApiError(
            403, "TIER_RPM_EXCEEDED",
            f"{tier['name']}档 RPM 上限为 {limit}，请求 {value} 已被拒绝",
        )
    return value


def assert_key_limit(connection, tier: dict[str, Any], org_id: str) -> None:
    limit = tier["key_limit"]
    if limit < 0:
        return
    row = connection.execute(
        "SELECT COUNT(*) AS n FROM gw_api_keys WHERE org_id=? AND revoked_at_ms IS NULL",
        (org_id,),
    ).fetchone()
    count = int(row["n"] if row is not None else 0)
    if count >= limit:
        raise ApiError(
            403, "TIER_KEY_LIMIT",
            f"{tier['name']}档最多 {limit} 把有效网关密钥，当前已有 {count} 把",
        )


def channel_allowed(tier: dict[str, Any], org_id: str, channel_row: Any) -> bool:
    owner = _column(channel_row, "org_id")
    scope = tier["channel_scope"]
    if scope == "dedicated":
        return owner == org_id
    if scope == "shared":
        return owner in (None, org_id)
    return False


def channel_scope_error(tier: dict[str, Any]) -> ApiError:
    if tier["channel_scope"] == "dedicated":
        return ApiError(
            403, "TIER_CHANNEL_REQUIRED",
            f"{tier['name']}档需要组织专属渠道；当前没有可用专属渠道",
        )
    return ApiError(
        403, "TIER_CHANNEL_FORBIDDEN",
        f"{tier['name']}档不能使用其他组织的专属渠道",
    )


def assert_asset_visibility(tier: dict[str, Any], visibility: str) -> None:
    allowed = tier.get("asset_visibility") or ["public"]
    if visibility not in allowed:
        raise ApiError(
            403, "TIER_ASSET_VISIBILITY",
            f"{tier['name']}档不能访问 {visibility} 资产；允许：{', '.join(allowed)}",
        )


def acquire_concurrency(key_id: str, limit: int) -> None:
    if limit <= 0:
        raise ApiError(429, "TIER_CONCURRENCY_LIMITED", "当前档位没有网关并发额度")
    with _ACTIVE_LOCK:
        if _ACTIVE.get(key_id, NON_NEGATIVE) >= limit:
            raise ApiError(
                429, "TIER_CONCURRENCY_LIMITED",
                f"该密钥并发上限为 {limit}，请等待当前请求完成",
            )
        _ACTIVE[key_id] = _ACTIVE.get(key_id, 0) + 1


def release_concurrency(key_id: str) -> None:
    with _ACTIVE_LOCK:
        current = _ACTIVE.get(key_id, 0)
        if current <= 1:
            _ACTIVE.pop(key_id, None)
        else:
            _ACTIVE[key_id] = current - 1
