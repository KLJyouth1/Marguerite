"""订单状态机：所有跃迁必须命中白名单，并写入 mt_order_transitions 回执。"""
from __future__ import annotations

from app.errors import ApiError
from app.multitenant.util import new_id, now_ms

LABELS = {
    "created": "已创建",
    "pending": "待支付",
    "paid": "已支付",
    "failed": "异常",
    "refunded": "已退款",
    "cancelled": "已取消",
    "anomaly": "异常待处理",
}

ALLOWED = {
    "created": {"pending", "cancelled"},
    "pending": {"paid", "cancelled", "failed", "anomaly"},
    "paid": {"refunded", "anomaly"},
    "anomaly": {"refunded", "cancelled"},
    "failed": set(),
    "refunded": set(),
    "cancelled": set(),
}


def transition(connection, order, to_status: str, *, actor_type: str, actor_id: str,
               reason: str = "", at_ms: int | None = None) -> dict:
    at = at_ms if at_ms is not None else now_ms()
    current = order["status"]
    if to_status not in LABELS:
        raise ApiError(422, "ORDER_STATUS_INVALID", f"未知订单状态：{to_status}")
    if current == to_status:
        return dict(order)
    if to_status not in ALLOWED.get(current, set()):
        raise ApiError(
            409, "ORDER_STATE_CONFLICT",
            f"订单状态 {LABELS.get(current, current)} 不能跃迁到 {LABELS.get(to_status, to_status)}",
        )
    cursor = connection.execute(
        """UPDATE mt_orders SET status=?,updated_at_ms=?,
        cancelled_at_ms=CASE WHEN ?='cancelled' THEN ? ELSE cancelled_at_ms END
        WHERE id=? AND status=?""",
        (to_status, at, to_status, at, order["id"], current),
    )
    if cursor.rowcount != 1:
        raise ApiError(409, "ORDER_STATE_CONFLICT", "并发更新导致订单状态已变化，请重试")
    connection.execute(
        """INSERT INTO mt_order_transitions
        (id,order_id,from_status,to_status,actor_type,actor_id,reason,created_at_ms)
        VALUES(?,?,?,?,?,?,?,?)""",
        (new_id(), order["id"], current, to_status, actor_type, actor_id, reason, at),
    )
    return dict(connection.execute("SELECT * FROM mt_orders WHERE id=?", (order["id"],)).fetchone())
