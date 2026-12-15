"""F6 应收应付与基础记账：核销驱动状态迁移 + append-only 红冲。

规则（PRD F6）：
* 收/付款单必须关联订单；核销后订单收款状态自动迁移（部分收款/已结清）；
* 应收/应付余额 = 订单额 − 有效核销额；
* 流水 append-only：改错走红冲（新增 reversal 行），不删改历史；
* MVP 不做总账/凭证/税务申报（P2 边界），只做业务流水与对账。
"""

from __future__ import annotations

from typing import Any

from app.errors import ApiError

from ..multitenant.audit import write_audit
from ..multitenant.util import new_id, now_ms
from . import ledger_order
from . import orders as orders_service
from .permissions import require_erp_role


def _payment_row(row: Any) -> dict:
    return {
        "id": row["id"], "org_id": row["org_id"], "order_id": row["order_id"],
        "direction": row["direction"], "amount_minor": int(row["amount_minor"]),
        "status": row["status"],
        "reversal_of_id": row["reversal_of_id"] if "reversal_of_id" in row.keys() else None,
        "memo": row["memo"], "actor_user_id": row["actor_user_id"],
        "created_at_ms": int(row["created_at_ms"]),
    }


def _apply_paid_transition(
    connection, *, org_id: str, order_row: Any, user_id: str, at_ms: int, reason: str,
) -> str:
    """按有效核销额把订单推进/回退到正确的收款态（走状态机合法边并留痕）。"""
    kind = str(order_row["kind"])
    paid = orders_service.effective_paid_minor(connection, org_id, str(order_row["id"]))
    target = orders_service.paid_status_target(
        kind, paid, int(order_row["total_minor"]), orders_service._movement_done_status(kind)
    )
    orders_service._transition(
        connection, org_id=org_id, order_row=order_row, to_status=target,
        reason=reason, user_id=user_id, at_ms=at_ms,
    )
    return target


def post_payment(
    connection, *, org_id: str, user_id: str, order_id: str, amount_minor: int,
    memo: str = "", at_ms: int | None = None,
) -> dict:
    """登记收（sales）/付（purchase）款并核销：状态自动迁移，余额随之更新。"""
    require_erp_role(connection, org_id=org_id, user_id=user_id, action="payment.write",
                     object_type="payment", object_id=order_id)
    if amount_minor <= 0:
        raise ApiError(422, "PAYMENT_AMOUNT_INVALID", "核销金额必须为正（分）")
    order = connection.execute(
        "SELECT * FROM erp_orders WHERE org_id=? AND id=?", (org_id, order_id)
    ).fetchone()
    if order is None:
        raise ApiError(404, "ORDER_NOT_FOUND", "订单不存在")
    kind = str(order["kind"])
    direction = "receipt" if kind == "sales" else "payment"
    done_status = orders_service._movement_done_status(kind)
    # settled 也放行到余额闸：已结清订单余额必为 0，任何正额核销都会以
    # PAYMENT_EXCEEDS_BALANCE 拒绝，而不是误报「须先完成出库/入库」。
    if str(order["status"]) not in (done_status, "partially_paid", "settled"):
        raise ApiError(
            422, "PAYMENT_NOT_ALLOWED",
            f"当前状态 {order['status']} 不允许核销；须先完成全部出库/入库（{done_status}）",
        )
    balance = int(order["total_minor"]) - orders_service.effective_paid_minor(connection, org_id, order_id)
    if amount_minor > balance:
        raise ApiError(
            409, "PAYMENT_EXCEEDS_BALANCE",
            f"核销额超过应收/应付余额：余额 {balance} 分，请求 {amount_minor} 分",
        )
    at = at_ms if at_ms is not None else now_ms()
    payment_id = new_id()
    connection.execute(
        """INSERT INTO erp_payments
        (id,org_id,order_id,direction,amount_minor,status,reversal_of_id,memo,actor_user_id,created_at_ms)
        VALUES(?,?,?,?,?,'posted',NULL,?,?,?)""",
        (payment_id, org_id, order_id, direction, amount_minor, memo[:500], user_id, at),
    )
    new_status = _apply_paid_transition(
        connection, org_id=org_id, order_row=order, user_id=user_id, at_ms=at,
        reason=f"payment:{payment_id}",
    )
    write_audit(
        connection, org_id=org_id, actor_type="user", actor_id=user_id,
        action=f"erp.payment.post.{direction}", object_type="payment", object_id=payment_id,
        after={"order_id": order_id, "amount_minor": amount_minor,
               "balance_minor": balance - amount_minor, "order_status": new_status},
        at_ms=at,
    )
    payment = connection.execute("SELECT * FROM erp_payments WHERE id=?", (payment_id,)).fetchone()
    return {"payment": _payment_row(payment),
            "order_status": new_status,
            "balance_minor": int(order["total_minor"]) - orders_service.effective_paid_minor(connection, org_id, order_id)}


def reverse_payment(
    connection, *, org_id: str, user_id: str, payment_id: str,
    memo: str = "", at_ms: int | None = None,
) -> dict:
    """红冲：原行保持不动，新增 status='reversal' 的对冲行；订单收款态按有效额回退。"""
    require_erp_role(connection, org_id=org_id, user_id=user_id, action="payment.write",
                     object_type="payment", object_id=payment_id)
    payment = connection.execute(
        "SELECT * FROM erp_payments WHERE org_id=? AND id=?", (org_id, payment_id)
    ).fetchone()
    if payment is None:
        raise ApiError(404, "PAYMENT_NOT_FOUND", "收付款流水不存在")
    if str(payment["status"]) != "posted":
        raise ApiError(409, "PAYMENT_ALREADY_REVERSED", "该流水已是红冲行，不能再冲")
    already = connection.execute(
        "SELECT 1 FROM erp_payments WHERE org_id=? AND reversal_of_id=?",
        (org_id, payment_id),
    ).fetchone()
    if already is not None:
        raise ApiError(409, "PAYMENT_ALREADY_REVERSED", "该流水已被红冲过，不能重复红冲")
    order = connection.execute(
        "SELECT * FROM erp_orders WHERE org_id=? AND id=?", (org_id, str(payment["order_id"]))
    ).fetchone()
    if order is None:
        raise ApiError(404, "ORDER_NOT_FOUND", "关联订单不存在")
    if str(order["status"]) == "closed":
        raise ApiError(409, "ORDER_CLOSED", "已关闭订单不允许红冲核销")
    at = at_ms if at_ms is not None else now_ms()
    reversal_id = new_id()
    connection.execute(
        """INSERT INTO erp_payments
        (id,org_id,order_id,direction,amount_minor,status,reversal_of_id,memo,actor_user_id,created_at_ms)
        VALUES(?,?,?,?,?,'reversal',?,?,?,?)""",
        (reversal_id, org_id, str(payment["order_id"]), str(payment["direction"]),
         int(payment["amount_minor"]), payment_id, memo[:500], user_id, at),
    )
    new_status = _apply_paid_transition(
        connection, org_id=org_id, order_row=order, user_id=user_id, at_ms=at,
        reason=f"reversal:{reversal_id}",
    )
    write_audit(
        connection, org_id=org_id, actor_type="user", actor_id=user_id,
        action=f"erp.payment.reverse.{payment['direction']}", object_type="payment",
        object_id=reversal_id,
        after={"reversal_of_id": payment_id, "order_status": new_status}, at_ms=at,
    )
    row = connection.execute("SELECT * FROM erp_payments WHERE id=?", (reversal_id,)).fetchone()
    return {"payment": _payment_row(row), "order_status": new_status,
            "balance_minor": int(order["total_minor"])
            - orders_service.effective_paid_minor(connection, org_id, str(payment["order_id"]))}


def list_payments(connection, *, org_id: str, user_id: str, order_id: str = "") -> list[dict]:
    require_erp_role(connection, org_id=org_id, user_id=user_id, action="payment.read",
                     object_type="payment")
    sql = "SELECT * FROM erp_payments WHERE org_id=?"
    params: list[str] = [org_id]
    if order_id:
        sql += " AND order_id=?"
        params.append(order_id)
    sql += ledger_order(connection)
    return [_payment_row(r) for r in connection.execute(sql, tuple(params)).fetchall()]


def ar_ap_balances(connection, org_id: str) -> list[dict]:
    """应收/应付余额表（内部用，不做角色检查）：余额 = 订单额 − 有效核销额。"""
    rows = connection.execute(
        """SELECT o.id,o.kind,o.doc_no,o.party_id,o.status,o.total_minor,
        COALESCE(SUM(CASE WHEN p.status='posted' THEN p.amount_minor
                          WHEN p.status='reversal' THEN -p.amount_minor ELSE 0 END),0) AS paid_minor
        FROM erp_orders o
        LEFT JOIN erp_payments p ON p.org_id=o.org_id AND p.order_id=o.id
        WHERE o.org_id=? AND o.kind IN ('sales','purchase')
        GROUP BY o.id ORDER BY o.created_at_ms, o.id""",
        (org_id,),
    ).fetchall()
    return [
        {
            "order_id": r["id"], "kind": r["kind"], "doc_no": r["doc_no"], "party_id": r["party_id"],
            "status": r["status"], "total_minor": int(r["total_minor"]),
            "paid_minor": int(r["paid_minor"]),
            "balance_minor": int(r["total_minor"]) - int(r["paid_minor"]),
        }
        for r in rows
    ]
