"""履约回执：权益发放/回收与退款渠道回执。"""
from __future__ import annotations

import json

from app.multitenant.util import new_id

# HARDCODED-CONSTANTS
# 套餐缺失时的额度缺省：0 表示「这笔回执不带额度」。
NO_QUOTA = 0


def record(connection, *, order, entitlement_id: str | None, action: str, plan, feature_keys: list[str],
           status: str, detail: dict, at_ms: int) -> dict:
    receipt_id = new_id()
    connection.execute(
        """INSERT INTO mt_fulfillment_receipts
        (id,order_id,entitlement_id,action,plan_code,plan_version,token_quota,edg_quota,
         feature_keys_json,status,detail_json,created_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?)""",
        (receipt_id, order["id"], entitlement_id, action, order["plan_code"], order["plan_version"],
         int(plan["token_quota"]) if plan else NO_QUOTA, int(plan["edg_quota"]) if plan else NO_QUOTA,
         json.dumps(feature_keys, ensure_ascii=False), status,
         json.dumps(detail, ensure_ascii=False, sort_keys=True), at_ms),
    )
    return dict(connection.execute("SELECT * FROM mt_fulfillment_receipts WHERE id=?", (receipt_id,)).fetchone())


def record_refund(connection, *, order, entitlement_id: str | None, channel: str, amount_minor: int,
                  plan, at_ms: int, actor_type: str = "system", actor_id: str = "system",
                  reason: str = "", provider_ref: str = "") -> dict:
    refund_id = new_id()
    connection.execute(
        """INSERT INTO mt_refunds
        (id,order_id,channel,amount_minor,status,provider_ref,reason,actor_type,actor_id,created_at_ms)
        VALUES(?,?,?,?,'succeeded',?,?,?,?,?)""",
        (refund_id, order["id"], channel, amount_minor, provider_ref, reason, actor_type, actor_id, at_ms),
    )
    return dict(connection.execute("SELECT * FROM mt_refunds WHERE id=?", (refund_id,)).fetchone())
