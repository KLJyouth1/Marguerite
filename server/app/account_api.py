"""买家自助端点（W2）：当前登录主体自己的订单 / 授权 / 设备 / 用量。

归属判据只有一条：会话中的 `mt_users.id`。
- 订单：按 `mt_memberships` 的组织成员身份可见（同一组织内的订单对成员可见）；
- 授权：经 `buyer_identity` 由 `mt_user_id` 找到 `license_user_id`，再读 `licenses`；
- 设备：`desktop_device_grants.user_id` 必须是当前用户；
- 用量：按 `mt_memberships` 读所属组织当期的 `mt_quota_balances` 账面
  （granted / consumed / 周期起止），只读、不写账、不调用 ensure_period
  （GET 绝不以读操作触发额度授予）。

四个端点都只返回本人数据：不接受任何「查谁」的参数，跨主体天然不可达，
因此不存在「用 403 泄露某条记录存在」的通道；没有数据时返回空列表而不是 404。
"""
from __future__ import annotations

import sqlite3
from datetime import datetime, timedelta, timezone

from fastapi import APIRouter, Depends, Query, Request
from starlette import status

from app import buyer_identity
from app.errors import ApiError
from app.multitenant.api import current_identity, database
from app.multitenant.usage_events import (
    DEFAULT_EVENT_LIMIT,
    MAX_EVENT_LIMIT,
    query_events,
)
from app.multitenant.util import now_ms
from app.relay_credits import (
    credits_for_tokens_limit,
    credits_for_tokens_remaining,
    credits_for_tokens_used,
)

router = APIRouter()

# HARDCODED-CONSTANTS
# 买家自助订单分页边界（与组织订单列表保持同一口径）。
DEFAULT_ACCOUNT_ORDER_LIMIT = 50
ACCOUNT_ORDER_LIMIT_MAX = 200
CURSOR_MAX_LENGTH = 200
# 用量事件游标比订单游标多带时间/分类字段，单独给更宽的长度上限（不是另一套口径）。
USAGE_CURSOR_MAX_LENGTH = 320
# 多取一条用于判断「还有下一页」，不把 has_more 暴露成墙钟/计数误差。
PAGE_PROBE_EXTRA = 1
_CURSOR_SEPARATOR = ":"


def _encode_cursor(created_at_ms: int, order_id: str) -> str:
    return f"{int(created_at_ms)}{_CURSOR_SEPARATOR}{order_id}"


def _decode_cursor(cursor: str | None) -> tuple[int, str] | None:
    """`created_at_ms:id` 的稳定游标；不带游标表示第一页。"""
    if not cursor:
        return None
    timestamp, _, order_id = cursor.partition(_CURSOR_SEPARATOR)
    if not order_id or not timestamp.isdigit():
        raise ApiError(status.HTTP_422_UNPROCESSABLE_ENTITY, "CURSOR_INVALID", "分页游标无效")
    return int(timestamp), order_id


def _order_dict(row: sqlite3.Row) -> dict:
    # mt_orders 没有独立的 order_no 列：对外用渠道单号，缺省回落到内部 id，
    # 保证前端展示的「订单号」与幂等键 id 一一对应且稳定。
    return {
        "id": row["id"],
        "order_no": row["provider_order_id"] or row["id"],
        "plan_code": row["plan_code"],
        "status": row["status"],
        "amount_minor": row["amount_minor"],
        "payable_minor": row["payable_minor"],
        "currency": row["currency"],
        "provider": row["provider"],
        "created_at_ms": row["created_at_ms"],
        "paid_at_ms": row["paid_at_ms"],
    }


# 用量展示的业务时区：与 app.multitenant.quota.BUSINESS_TZ 同值
# （Asia/Shanghai，UTC+8，无夏令时）。周期起止本身取账面
# period_start_ms / period_end_ms，这里只做毫秒到日期/时间的格式化，
# 不参与周期切分。
_BUSINESS_TZ = timezone(timedelta(hours=8))

# mt_quota_balances 的 unit 是原始账本单位；对外原样返回，不换算、不改名。
# label 只是给用量页分项表的展示名。
USAGE_UNIT_LABELS = {"token": "Token 用量", "edg_cache": "缓存用量（EDG）"}
USAGE_UNIT_NAMES = {"token": "tokens", "edg_cache": "edg_cache"}


def _usage_date(ms: int) -> str:
    """账面毫秒 → 业务时区的 YYYY-MM-DD。"""
    return datetime.fromtimestamp(ms / 1000, _BUSINESS_TZ).date().isoformat()


def _usage_datetime(ms: int) -> str:
    """账面毫秒 → 业务时区的 ISO 8601（秒精度，带 +08:00）。"""
    return datetime.fromtimestamp(ms / 1000, _BUSINESS_TZ).isoformat(timespec="seconds")


@router.get("/account/usage")
def account_usage(request: Request, identity: dict = Depends(current_identity)):
    """当前用户所属组织的当期配额用量（只读，见约定稿
    docs/design/commerce-usage-api-contract-2026-11-30.md 形状 A）。

    数据来源只有一处：`mt_quota_balances` 当期行（period_start_ms <= now
    < period_end_ms）的 granted / consumed。`consumed` 由网关计量
    （QuotaService.consume）真实扣减写入，本接口不写账、不估算。

    积分口径（P3 接线，定价文档 §1.2 / §3.2）：底层账本仍是 token，
    本接口在 token 汇总之外另给一个 `credits` 块——按公布换算表把
    token 总量折算成积分展示（输出口径：1 积分 = 2000 token，余额
    只少不多、已用只多不少；换算率本身不进 API，前端按公布的换算表
    换算展示）。`credits` 里只有积分数字与单位，没有任何金额、价格、
    上游名、谷峰信息；用户侧只看到积分。分项里 token 行同样带一个
    `credits` 子对象，edg_cache 行没有（非模型用量，不折算）。
    没有 token 账面行时不返回 `credits`（与 `totals` 同规则，不用 0 冒充）。

    诚实口径（与本文件其他端点一致，不用 0 冒充）：
    - 未登录 → 401（current_identity），不返回 200 + 空数据；
    - 没有当期账面行 → `items: []` 且不返回 `totals` / `credits` / 周期字段，
      前端按约定显示“暂无用量记录”与“接口未返回汇总用量”，不补 0；
    - `totals` 只汇总 token 单元（跨组织求和）；edg_cache 只出现在分项里；
    - 分项没有 `model` 字段：计量账本（mt_metering_ledger）只有
      traffic_class / source_id，没有按模型拆分的用量，缺失就省略，
      前端逐格写“接口未返回该字段”，不编造模型名；
    - `period_end` 是周期内最后一天（period_end_ms 是左闭右开的下周期起点，
      减 1ms 再取日期）；`resets_at` 是下周期起点的准确时刻。
    """
    user_id = identity["user"]["id"]
    at = now_ms()
    items: list[dict] = []
    token_used = 0
    token_limit = 0
    token_remaining = 0
    has_token = False
    period_start_ms: int | None = None
    period_end_ms: int | None = None
    with database(request).connection() as connection:
        org_ids = [
            row["org_id"]
            for row in connection.execute(
                "SELECT org_id FROM mt_memberships WHERE user_id=? ORDER BY org_id",
                (user_id,),
            ).fetchall()
        ]
        multi_org = len(org_ids) > 1
        for org_id in org_ids:
            rows = connection.execute(
                """SELECT unit,granted,consumed,period_start_ms,period_end_ms,updated_at_ms
                   FROM mt_quota_balances WHERE org_id=? AND period_start_ms<=? AND period_end_ms>?
                   ORDER BY unit""",
                (org_id, at, at),
            ).fetchall()
            for row in rows:
                granted = int(row["granted"])
                consumed = int(row["consumed"])
                # 与 /api/v1/me/overview 的 available 口径一致：剩余不为负。
                remaining = max(0, granted - consumed)
                unit = str(row["unit"])
                label = USAGE_UNIT_LABELS.get(unit, unit)
                if multi_org:
                    label = f"{label} · {org_id}"
                items.append({
                    "label": label,
                    "used": consumed,
                    "limit": granted,
                    "remaining": remaining,
                    "unit": USAGE_UNIT_NAMES.get(unit, unit),
                    "updated_at": _usage_datetime(int(row["updated_at_ms"])),
                    **({"credits": {
                        "used": credits_for_tokens_used(consumed),
                        "limit": credits_for_tokens_limit(granted),
                        "remaining": credits_for_tokens_remaining(remaining),
                        "unit": "credits",
                    }} if unit == "token" else {}),
                })
                if unit == "token":
                    has_token = True
                    token_used += consumed
                    token_limit += granted
                    token_remaining += remaining
                start = int(row["period_start_ms"])
                end = int(row["period_end_ms"])
                period_start_ms = start if period_start_ms is None else min(period_start_ms, start)
                period_end_ms = end if period_end_ms is None else max(period_end_ms, end)
    payload: dict = {"items": items}
    if has_token:
        payload["totals"] = {
            "used": token_used,
            "limit": token_limit,
            "remaining": token_remaining,
            "unit": "tokens",
        }
        payload["unit"] = "tokens"
        # 积分口径（P3）：只含积分数字与单位，不含金额、价格、换算率、上游名。
        payload["credits"] = {
            "used": credits_for_tokens_used(token_used),
            "limit": credits_for_tokens_limit(token_limit),
            "remaining": credits_for_tokens_remaining(token_remaining),
            "unit": "credits",
            "basis": "按公布换算表折算，仅供展示",
        }
    if period_start_ms is not None and period_end_ms is not None:
        payload["period_start"] = _usage_date(period_start_ms)
        payload["period_end"] = _usage_date(period_end_ms - 1)
        payload["resets_at"] = _usage_datetime(period_end_ms)
    return payload


def _current_usage_period() -> str:
    return datetime.now(_BUSINESS_TZ).strftime("%Y-%m")


def _usage_event_payload(
    request: Request,
    identity: dict,
    *,
    org_id: str | None,
    period: str | None,
    model: str | None,
    model_status: str | None,
    category: str | None,
    start_ms: int | None,
    end_ms: int | None,
    unit: str,
    user_filter: str | None,
    limit: int,
    cursor: str | None,
    include_events: bool,
) -> dict:
    # 未给任何时间条件时默认当前业务账期；显式 start/end 表示按事件发生
    # 时间查询，不再叠加默认账期，避免历史时间范围被当前月份悄悄裁掉。
    if period is None and start_ms is None and end_ms is None:
        period = _current_usage_period()
    user_id = identity["user"]["id"]
    with database(request).connection() as connection:
        return query_events(
            connection,
            user_id=user_id,
            org_id=org_id,
            period=period,
            model=model,
            model_status=model_status,
            category=category,
            unit=unit,
            start_ms=start_ms,
            end_ms=end_ms,
            user_filter=user_filter,
            limit=limit,
            cursor=cursor,
            include_events=include_events,
        )


@router.get("/account/usage/events")
def account_usage_events(
    request: Request,
    org_id: str | None = Query(default=None, max_length=128),
    period: str | None = Query(default=None, description="YYYY-MM，默认当前业务账期"),
    model: str | None = Query(default=None, max_length=191),
    model_status: str | None = Query(default=None),
    category: str | None = Query(default=None),
    start_ms: int | None = Query(default=None, ge=0),
    end_ms: int | None = Query(default=None, ge=0),
    unit: str = Query(default="token"),
    user_filter: str | None = Query(default=None, alias="user_id", max_length=128),
    limit: int = Query(default=DEFAULT_EVENT_LIMIT, ge=1, le=MAX_EVENT_LIMIT),
    cursor: str | None = Query(default=None, max_length=USAGE_CURSOR_MAX_LENGTH),
    identity: dict = Depends(current_identity),
):
    """可审计用量明细；授权与汇总共用 query_events 的成员关系过滤。"""
    return _usage_event_payload(
        request, identity, org_id=org_id, period=period, model=model,
        model_status=model_status, category=category, start_ms=start_ms, end_ms=end_ms, unit=unit,
        user_filter=user_filter, limit=limit, cursor=cursor, include_events=True,
    )


@router.get("/account/usage/summary")
def account_usage_summary(
    request: Request,
    org_id: str | None = Query(default=None, max_length=128),
    period: str | None = Query(default=None, description="YYYY-MM，默认当前业务账期"),
    model: str | None = Query(default=None, max_length=191),
    model_status: str | None = Query(default=None),
    category: str | None = Query(default=None),
    start_ms: int | None = Query(default=None, ge=0),
    end_ms: int | None = Query(default=None, ge=0),
    unit: str = Query(default="token"),
    user_filter: str | None = Query(default=None, alias="user_id", max_length=128),
    identity: dict = Depends(current_identity),
):
    """分类/模型/组织汇总；缺失指标保留 null，并给出覆盖事件数与原因。"""
    payload = _usage_event_payload(
        request, identity, org_id=org_id, period=period, model=model,
        model_status=model_status, category=category, start_ms=start_ms, end_ms=end_ms, unit=unit,
        user_filter=user_filter, limit=DEFAULT_EVENT_LIMIT, cursor=None,
        include_events=False,
    )
    payload.pop("events", None)
    payload.pop("next_cursor", None)
    return payload


@router.get("/account/orders")
def account_orders(
    request: Request,
    limit: int = Query(default=DEFAULT_ACCOUNT_ORDER_LIMIT, ge=1, le=ACCOUNT_ORDER_LIMIT_MAX),
    cursor: str | None = Query(default=None, max_length=CURSOR_MAX_LENGTH),
    identity: dict = Depends(current_identity),
):
    """当前用户所属组织里可见的订单，按 (created_at_ms, id) 倒序稳定翻页。"""
    user_id = identity["user"]["id"]
    decoded = _decode_cursor(cursor)
    params: list[object] = [user_id]
    after = ""
    if decoded is not None:
        after = " AND (o.created_at_ms < ? OR (o.created_at_ms = ? AND o.id < ?))"
        params.extend([decoded[0], decoded[0], decoded[1]])
    params.append(limit + PAGE_PROBE_EXTRA)
    with database(request).connection() as connection:
        rows = connection.execute(
            f"""SELECT o.id,o.provider_order_id,o.plan_code,o.status,o.amount_minor,o.payable_minor,
                       o.currency,o.provider,o.created_at_ms,o.paid_at_ms
                FROM mt_orders o
                JOIN mt_memberships m ON m.org_id=o.org_id AND m.user_id=?
                WHERE 1=1{after}
                ORDER BY o.created_at_ms DESC, o.id DESC
                LIMIT ?""",
            tuple(params),
        ).fetchall()
    page = rows[:limit]
    if len(rows) > limit:
        last_row = page[len(page) - PAGE_PROBE_EXTRA]
        next_cursor = _encode_cursor(last_row["created_at_ms"], last_row["id"])
    else:
        next_cursor = None
    return {"items": [_order_dict(row) for row in page], "next_cursor": next_cursor}


@router.get("/account/licenses")
def account_licenses(request: Request, identity: dict = Depends(current_identity)):
    """桌面授权 + 该邮箱在市场已签发的许可摘要（只读）。"""
    user_id = identity["user"]["id"]
    payload: dict = {"email": "", "licenses": [], "market_licenses": []}
    with database(request).connection() as connection:
        identity_row = buyer_identity.find_by_mt_user(connection, user_id)
        if identity_row is None:
            return payload
        email = str(identity_row["email"])
        payload["email"] = email
        license_user_id = identity_row["license_user_id"]
        if license_user_id:
            row = connection.execute(
                """SELECT lu.email AS license_email,l.id AS license_id,l.tier_id,l.status,
                          l.activated_at,l.revoked_at,l.source
                   FROM license_users lu LEFT JOIN licenses l ON l.user_id=lu.id
                   WHERE lu.id=?""",
                (license_user_id,),
            ).fetchone()
            if row is not None:
                payload["email"] = row["license_email"] or email
                if row["license_id"]:
                    payload["licenses"].append({
                        "id": row["license_id"], "tier_id": row["tier_id"], "status": row["status"],
                        "activated_at": row["activated_at"], "revoked_at": row["revoked_at"],
                        "source": row["source"],
                    })
        payload["market_licenses"] = _market_licenses(connection, email)
    return payload


def _market_licenses(connection, email: str) -> list[dict]:
    """市场许可摘要：market_licenses 只在支付成功后签发，存在即视为已支付。"""
    try:
        rows = connection.execute(
            "SELECT order_id,status FROM market_licenses WHERE buyer_email=? ORDER BY issued_at DESC,id",
            (buyer_identity.normalize_email(email),),
        ).fetchall()
    except sqlite3.OperationalError as exc:
        if "no such table" in str(exc).lower():
            return []
        raise
    return [{"order_id": row["order_id"], "status": row["status"]} for row in rows]


@router.get("/account/devices")
def account_devices(request: Request, identity: dict = Depends(current_identity)):
    """当前用户发起的桌面设备码登录记录；永不返回 device_code_hash。"""
    with database(request).connection() as connection:
        rows = connection.execute(
            """SELECT user_code,client_name,status,created_at_ms,expires_at_ms
               FROM desktop_device_grants WHERE user_id=? ORDER BY created_at_ms DESC,user_code""",
            (identity["user"]["id"],),
        ).fetchall()
    return {"items": [dict(row) for row in rows]}
