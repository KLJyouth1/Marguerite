"""优惠码：有效期、总量/单用户次数、互斥与叠加规则。"""
from __future__ import annotations

import json

from app.errors import ApiError
from app.multitenant.util import new_id, now_ms

MAX_CODES_PER_ORDER = 3


def normalize(code: str) -> str:
    return (code or "").strip().upper()


def _coupon(connection, code: str):
    row = connection.execute("SELECT * FROM mt_coupons WHERE code=?", (code,)).fetchone()
    if row is None:
        raise ApiError(404, "COUPON_NOT_FOUND", f"优惠码不存在：{code}")
    return row


def _user_used(connection, code: str, org_id: str) -> int:
    row = connection.execute(
        "SELECT COUNT(*) AS total FROM mt_coupon_redemptions WHERE coupon_code=? AND org_id=? AND status IN ('reserved','used')",
        (code, org_id),
    ).fetchone()
    return int(row["total"])


def _discount_for(remaining: int, coupon) -> int:
    if coupon["kind"] == "percent":
        value = remaining * int(coupon["value"]) // 10000
    else:
        value = int(coupon["value"])
    if coupon["max_discount_minor"] is not None:
        value = min(value, int(coupon["max_discount_minor"]))
    return max(0, min(value, remaining))


def quote(connection, codes: list[str], org_id: str, amount_minor: int,
          at_ms: int | None = None) -> dict:
    at = at_ms if at_ms is not None else now_ms()
    normalized = []
    for code in codes or []:
        value = normalize(code)
        if value and value not in normalized:
            normalized.append(value)
    if not normalized:
        return {"codes": [], "items": [], "discount_minor": 0, "stack_group": None}
    if len(normalized) > MAX_CODES_PER_ORDER:
        raise ApiError(422, "COUPON_TOO_MANY", f"单个订单最多使用 {MAX_CODES_PER_ORDER} 个优惠码")

    selected = []
    for code in normalized:
        coupon = _coupon(connection, code)
        if not coupon["active"]:
            raise ApiError(409, "COUPON_INACTIVE", f"优惠码已停用：{code}")
        if at < coupon["valid_from_ms"] or at >= coupon["valid_to_ms"]:
            raise ApiError(409, "COUPON_EXPIRED", f"优惠码不在有效期内：{code}")
        if amount_minor < coupon["min_amount_minor"]:
            raise ApiError(422, "COUPON_MIN_AMOUNT", f"订单金额未达到优惠码门槛：{code}")
        if coupon["total_limit"] is not None and coupon["used_count"] >= coupon["total_limit"]:
            raise ApiError(409, "COUPON_EXHAUSTED", f"优惠码次数已用完：{code}")
        if _user_used(connection, code, org_id) >= coupon["per_user_limit"]:
            raise ApiError(409, "COUPON_USER_LIMIT", f"该组织已用完优惠码次数：{code}")
        selected.append(coupon)

    if len(selected) > 1 and any(not coupon["stackable"] for coupon in selected):
        raise ApiError(409, "COUPON_NOT_STACKABLE", "所选优惠码包含不可叠加项，请只保留一个")
    groups = [coupon["stack_group"] for coupon in selected]
    if len(set(groups)) != len(groups):
        raise ApiError(409, "COUPON_GROUP_CONFLICT", "同一互斥组内只能使用一个优惠码")

    selected.sort(key=lambda coupon: (coupon["stack_group"], coupon["code"]))
    remaining = amount_minor
    items = []
    discount_total = 0
    for coupon in selected:
        discount = _discount_for(remaining, coupon)
        remaining -= discount
        discount_total += discount
        items.append({
            "code": coupon["code"], "name": coupon["name"], "kind": coupon["kind"],
            "value": coupon["value"], "discount_minor": discount,
            "stack_group": coupon["stack_group"], "stackable": bool(coupon["stackable"]),
        })
    return {
        "codes": [coupon["code"] for coupon in selected],
        "items": items, "discount_minor": discount_total,
        "stack_group": groups[0] if len(set(groups)) == 1 else None,
        "snapshot": json.dumps(items, ensure_ascii=False, sort_keys=True),
    }


def reserve(connection, quoted: dict, *, org_id: str, user_id: str, order_id: str,
            at_ms: int | None = None) -> None:
    at = at_ms if at_ms is not None else now_ms()
    for item in quoted.get("items", []):
        code = item["code"]
        cursor = connection.execute(
            """UPDATE mt_coupons SET used_count=used_count+1,updated_at_ms=?
            WHERE code=? AND active=1 AND (total_limit IS NULL OR used_count<total_limit)""",
            (at, code),
        )
        if cursor.rowcount != 1:
            raise ApiError(409, "COUPON_EXHAUSTED", f"优惠码次数已用完：{code}")
        if _user_used(connection, code, org_id) >= _coupon(connection, code)["per_user_limit"]:
            # 预占前复核单用户次数；超限时回滚本次 used_count 自增
            connection.execute("UPDATE mt_coupons SET used_count=used_count-1 WHERE code=?", (code,))
            raise ApiError(409, "COUPON_USER_LIMIT", f"该组织已用完优惠码次数：{code}")
        connection.execute(
            """INSERT INTO mt_coupon_redemptions
            (id,coupon_code,org_id,user_id,order_id,discount_minor,status,created_at_ms,updated_at_ms)
            VALUES(?,?,?,?,?,?,'reserved',?,?)""",
            (new_id(), code, org_id, user_id, order_id, item["discount_minor"], at, at),
        )


def commit(connection, order_id: str, at_ms: int | None = None) -> None:
    connection.execute(
        "UPDATE mt_coupon_redemptions SET status='used',updated_at_ms=? WHERE order_id=? AND status='reserved'",
        (at_ms if at_ms is not None else now_ms(), order_id),
    )


def release(connection, order_id: str, at_ms: int | None = None) -> list[str]:
    at = at_ms if at_ms is not None else now_ms()
    rows = connection.execute(
        "SELECT coupon_code FROM mt_coupon_redemptions WHERE order_id=? AND status='reserved'", (order_id,),
    ).fetchall()
    for row in rows:
        connection.execute(
            "UPDATE mt_coupons SET used_count=CASE WHEN used_count>0 THEN used_count-1 ELSE 0 END,updated_at_ms=? WHERE code=?",
            (at, row["coupon_code"]),
        )
    connection.execute(
        "UPDATE mt_coupon_redemptions SET status='void',updated_at_ms=? WHERE order_id=? AND status='reserved'",
        (at, order_id),
    )
    return [row["coupon_code"] for row in rows]


def reconcile(connection) -> list[dict]:
    rows = connection.execute(
        """SELECT c.code,c.used_count,
        (SELECT COUNT(*) FROM mt_coupon_redemptions r WHERE r.coupon_code=c.code AND r.status IN ('reserved','used')) AS counted
        FROM mt_coupons c"""
    ).fetchall()
    return [
        {"code": row["code"], "used_count": row["used_count"], "counted": row["counted"]}
        for row in rows if row["used_count"] != row["counted"]
    ]
