"""买家自助端点（W2）：当前登录主体自己的订单 / 授权 / 设备。

归属判据只有一条：会话中的 `mt_users.id`。
- 订单：按 `mt_memberships` 的组织成员身份可见（同一组织内的订单对成员可见）；
- 授权：经 `buyer_identity` 由 `mt_user_id` 找到 `license_user_id`，再读 `licenses`；
- 设备：`desktop_device_grants.user_id` 必须是当前用户。

三个端点都只返回本人数据：不接受任何「查谁」的参数，跨主体天然不可达，
因此不存在「用 403 泄露某条记录存在」的通道；没有数据时返回空列表而不是 404。
"""
from __future__ import annotations

import sqlite3

from fastapi import APIRouter, Depends, Query, Request
from starlette import status

from app import buyer_identity
from app.errors import ApiError
from app.multitenant.api import current_identity, database

router = APIRouter()

# HARDCODED-CONSTANTS
# 买家自助订单分页边界（与组织订单列表保持同一口径）。
DEFAULT_ACCOUNT_ORDER_LIMIT = 50
ACCOUNT_ORDER_LIMIT_MAX = 200
CURSOR_MAX_LENGTH = 200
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
        email = str(identity_row["email"]) if identity_row else ""
        payload["email"] = email
        direct = connection.execute("SELECT id FROM license_users WHERE mt_user_id=?", (user_id,)).fetchone()
        license_user_id = direct["id"] if direct else (identity_row["license_user_id"] if identity_row else None)
        if license_user_id:
            row = connection.execute(
                """SELECT lu.email AS license_email,l.id AS license_id,l.tier_id,l.status,
                          l.activated_at,l.revoked_at,l.source
                   FROM license_users lu LEFT JOIN licenses l ON l.user_id=lu.id
                   WHERE lu.id=? AND (lu.mt_user_id=? OR lu.mt_user_id IS NULL)""",
                (license_user_id, user_id),
            ).fetchone()
            if row is not None:
                payload["email"] = row["license_email"] or email
                if row["license_id"]:
                    payload["licenses"].append({
                        "id": row["license_id"], "tier_id": row["tier_id"], "status": row["status"],
                        "activated_at": row["activated_at"], "revoked_at": row["revoked_at"],
                        "source": row["source"],
                    })
        if email:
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
