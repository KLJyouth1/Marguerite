"""ERP API：FastAPI 薄壳，复用 server/ 既有授权面（Bearer/cookie + CSRF）。

所有端点强制租户过滤：org_id 由请求方指定，但每个服务调用都在事务内
先过 require_erp_role（非成员 404、越权 403 并留痕）。
"""

from __future__ import annotations

from fastapi import APIRouter, Depends, Request
from fastapi.responses import Response
from pydantic import BaseModel, ConfigDict, Field

from app.errors import ApiError

from ..multitenant.api import current_identity, database, writable_identity
from ..multitenant.audit import write_audit
from ..multitenant.util import now_ms
from . import inventory, master, orders, payments, permissions, reports

router = APIRouter(prefix="/erp", tags=["erp"])


class MasterInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)

    org_id: str = Field(min_length=1, max_length=100)
    kind: str = Field(pattern="^(customer|supplier|product)$")
    code: str = Field(min_length=1, max_length=64)
    name: str = Field(min_length=1, max_length=200)
    unit: str = Field(default="件", max_length=32)
    spec: str = Field(default="", max_length=200)
    tax_rate_bp: int = Field(default=0, ge=0, le=13000)
    opening_qty_milli: int = Field(default=0, ge=0)


class MasterUpdateInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)

    org_id: str = Field(min_length=1, max_length=100)
    kind: str = Field(pattern="^(customer|supplier|product)$")
    name: str | None = Field(default=None, max_length=200)
    unit: str | None = Field(default=None, max_length=32)
    spec: str | None = Field(default=None, max_length=200)
    tax_rate_bp: int | None = Field(default=None, ge=0, le=13000)


class MemberInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)

    org_id: str = Field(min_length=1, max_length=100)
    email: str = Field(max_length=320)
    role: str = Field(max_length=20)


class StockDocInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)

    org_id: str = Field(min_length=1, max_length=100)
    kind: str = Field(pattern="^(inbound|outbound|count)$")
    lines: list[dict] = Field(min_length=1)
    memo: str = Field(default="", max_length=500)


class StockCountConfirmInput(BaseModel):
    org_id: str = Field(min_length=1, max_length=100)


class OrderInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)

    org_id: str = Field(min_length=1, max_length=100)
    kind: str = Field(pattern="^(sales|purchase)$")
    party_id: str = Field(min_length=1, max_length=100)
    doc_no: str = Field(default="", max_length=80)
    memo: str = Field(default="", max_length=200)
    items: list[dict] = Field(min_length=1)


class OrderMoveInput(BaseModel):
    org_id: str = Field(min_length=1, max_length=100)
    lines: list[dict] = Field(min_length=1)


class PaymentInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)

    org_id: str = Field(min_length=1, max_length=100)
    order_id: str = Field(min_length=1, max_length=100)
    amount_minor: int = Field(gt=0)
    memo: str = Field(default="", max_length=500)


class PaymentReverseInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)

    org_id: str = Field(min_length=1, max_length=100)
    memo: str = Field(default="", max_length=500)


@router.post("/members")
def set_member(payload: MemberInput, request: Request,
               identity: dict = Depends(writable_identity)) -> dict:
    database_ = database(request)
    with database_.transaction() as connection:
        permissions.require_erp_role(connection, org_id=payload.org_id,
                                     user_id=identity["user"]["id"], action="member.manage",
                                     object_type="erp_member", object_id=payload.email)
        user = connection.execute(
            "SELECT id FROM mt_users WHERE email=?", (payload.email.strip().lower(),)
        ).fetchone()
        if user is None:
            raise ApiError(404, "USER_NOT_FOUND", "该邮箱尚未注册")
        permissions.set_member_role(connection, org_id=payload.org_id, user_id=user["id"],
                                    role=payload.role, at_ms=now_ms())
        write_audit(connection, org_id=payload.org_id, actor_type="user",
                    actor_id=identity["user"]["id"], action="erp.member.set",
                    object_type="erp_member", object_id=user["id"],
                    after={"role": payload.role})
    return {"org_id": payload.org_id, "user_id": user["id"], "role": payload.role}


@router.get("/members")
def list_members(org_id: str, request: Request,
                 identity: dict = Depends(current_identity)) -> list[dict]:
    with database(request).transaction() as connection:
        permissions.require_erp_role(connection, org_id=org_id,
                                     user_id=identity["user"]["id"], action="member.manage",
                                     object_type="erp_member")
        rows = connection.execute(
            """SELECT m.user_id,m.role,u.email FROM erp_members m
            JOIN mt_users u ON u.id=m.user_id WHERE m.org_id=? ORDER BY m.role,u.email""",
            (org_id,),
        ).fetchall()
    return [{"user_id": r["user_id"], "role": r["role"], "email": r["email"]} for r in rows]


@router.post("/master")
def create_master(payload: MasterInput, request: Request,
                  identity: dict = Depends(writable_identity)) -> dict:
    with database(request).transaction() as connection:
        return master.create_master(
            connection, org_id=payload.org_id, user_id=identity["user"]["id"],
            kind=payload.kind, code=payload.code, name=payload.name, unit=payload.unit,
            spec=payload.spec, tax_rate_bp=payload.tax_rate_bp,
            opening_qty_milli=payload.opening_qty_milli,
        )


@router.patch("/master/{item_id}")
def update_master(item_id: str, payload: MasterUpdateInput, request: Request,
                  identity: dict = Depends(writable_identity)) -> dict:
    with database(request).transaction() as connection:
        return master.update_master(
            connection, org_id=payload.org_id, user_id=identity["user"]["id"],
            kind=payload.kind, item_id=item_id, name=payload.name, unit=payload.unit,
            spec=payload.spec, tax_rate_bp=payload.tax_rate_bp,
        )


@router.post("/master/{item_id}/disable")
def disable_master(item_id: str, payload: MasterUpdateInput, request: Request,
                   identity: dict = Depends(writable_identity)) -> dict:
    with database(request).transaction() as connection:
        return master.disable_master(
            connection, org_id=payload.org_id, user_id=identity["user"]["id"],
            kind=payload.kind, item_id=item_id,
        )


@router.delete("/master/{item_id}")
def delete_master(item_id: str, org_id: str, kind: str, request: Request,
                  identity: dict = Depends(writable_identity)) -> dict:
    with database(request).transaction() as connection:
        return master.delete_master(
            connection, org_id=org_id, user_id=identity["user"]["id"],
            kind=kind, item_id=item_id,
        )


@router.get("/master")
def list_master(org_id: str, kind: str, request: Request,
                identity: dict = Depends(current_identity)) -> list[dict]:
    with database(request).transaction() as connection:
        return master.list_master(connection, org_id=org_id, user_id=identity["user"]["id"],
                                  kind=kind)


@router.post("/stock/documents")
def post_stock_document(payload: StockDocInput, request: Request,
                        identity: dict = Depends(writable_identity)) -> dict:
    with database(request).transaction() as connection:
        if payload.kind == "count":
            return inventory.create_count(
                connection, org_id=payload.org_id, user_id=identity["user"]["id"],
                lines=payload.lines, memo=payload.memo,
            )
        return inventory.post_document(
            connection, org_id=payload.org_id, user_id=identity["user"]["id"],
            kind=payload.kind, lines=payload.lines, memo=payload.memo,
        )


@router.post("/stock/documents/{doc_id}/confirm")
def confirm_stock_document(doc_id: str, payload: StockCountConfirmInput, request: Request,
                           identity: dict = Depends(writable_identity)) -> dict:
    with database(request).transaction() as connection:
        return inventory.confirm_count(
            connection, org_id=payload.org_id, user_id=identity["user"]["id"], doc_id=doc_id,
        )


@router.get("/stock")
def stock_balance(org_id: str, request: Request,
                  identity: dict = Depends(current_identity)) -> list[dict]:
    with database(request).transaction() as connection:
        return inventory.list_balance(connection, org_id=org_id, user_id=identity["user"]["id"])


@router.get("/stock/moves")
def stock_moves(org_id: str, request: Request, product_id: str = "",
                identity: dict = Depends(current_identity)) -> list[dict]:
    with database(request).transaction() as connection:
        return inventory.list_moves(connection, org_id=org_id, user_id=identity["user"]["id"],
                                    product_id=product_id)


@router.post("/orders")
def create_order(payload: OrderInput, request: Request,
                 identity: dict = Depends(writable_identity)) -> dict:
    with database(request).transaction() as connection:
        return orders.create_order(
            connection, org_id=payload.org_id, user_id=identity["user"]["id"],
            kind=payload.kind, party_id=payload.party_id, items=payload.items,
            doc_no=payload.doc_no, memo=payload.memo,
        )


@router.get("/orders")
def list_orders(org_id: str, kind: str, request: Request, status: str = "",
                identity: dict = Depends(current_identity)) -> list[dict]:
    with database(request).transaction() as connection:
        return orders.list_orders(connection, org_id=org_id, user_id=identity["user"]["id"],
                                  kind=kind, status=status)


@router.get("/orders/{order_id}")
def get_order(order_id: str, org_id: str, request: Request,
              identity: dict = Depends(current_identity)) -> dict:
    with database(request).transaction() as connection:
        return orders.get_order(connection, org_id=org_id, user_id=identity["user"]["id"],
                                order_id=order_id)


@router.post("/orders/{order_id}/confirm")
def confirm_order(order_id: str, payload: StockCountConfirmInput, request: Request,
                  identity: dict = Depends(writable_identity)) -> dict:
    with database(request).transaction() as connection:
        return orders.confirm_order(connection, org_id=payload.org_id,
                                    user_id=identity["user"]["id"], order_id=order_id)


@router.post("/orders/{order_id}/cancel")
def cancel_order(order_id: str, payload: StockCountConfirmInput, request: Request,
                 identity: dict = Depends(writable_identity)) -> dict:
    with database(request).transaction() as connection:
        return orders.cancel_order(connection, org_id=payload.org_id,
                                   user_id=identity["user"]["id"], order_id=order_id)


@router.post("/orders/{order_id}/close")
def close_order(order_id: str, payload: StockCountConfirmInput, request: Request,
                identity: dict = Depends(writable_identity)) -> dict:
    with database(request).transaction() as connection:
        return orders.close_order(connection, org_id=payload.org_id,
                                  user_id=identity["user"]["id"], order_id=order_id)


@router.post("/orders/{order_id}/move")
def move_order(order_id: str, payload: OrderMoveInput, request: Request,
               identity: dict = Depends(writable_identity)) -> dict:
    with database(request).transaction() as connection:
        return orders.move_order(connection, org_id=payload.org_id,
                                 user_id=identity["user"]["id"], order_id=order_id,
                                 lines=payload.lines)


@router.post("/payments")
def post_payment(payload: PaymentInput, request: Request,
                 identity: dict = Depends(writable_identity)) -> dict:
    with database(request).transaction() as connection:
        return payments.post_payment(
            connection, org_id=payload.org_id, user_id=identity["user"]["id"],
            order_id=payload.order_id, amount_minor=payload.amount_minor, memo=payload.memo,
        )


@router.post("/payments/{payment_id}/reverse")
def reverse_payment(payment_id: str, payload: PaymentReverseInput, request: Request,
                    identity: dict = Depends(writable_identity)) -> dict:
    with database(request).transaction() as connection:
        return payments.reverse_payment(
            connection, org_id=payload.org_id, user_id=identity["user"]["id"],
            payment_id=payment_id, memo=payload.memo,
        )


@router.get("/payments")
def list_payments(org_id: str, request: Request, order_id: str = "",
                  identity: dict = Depends(current_identity)) -> list[dict]:
    with database(request).transaction() as connection:
        return payments.list_payments(connection, org_id=org_id, user_id=identity["user"]["id"],
                                      order_id=order_id)


@router.get("/reports/stock")
def report_stock(org_id: str, request: Request,
                 identity: dict = Depends(current_identity)) -> dict:
    with database(request).transaction() as connection:
        return reports.stock_balance(connection, org_id=org_id, user_id=identity["user"]["id"])


@router.get("/reports/sales")
def report_sales(org_id: str, request: Request,
                 identity: dict = Depends(current_identity)) -> dict:
    with database(request).transaction() as connection:
        return reports.sales_ranking(connection, org_id=org_id, user_id=identity["user"]["id"])


@router.get("/reports/purchase")
def report_purchase(org_id: str, request: Request,
                    identity: dict = Depends(current_identity)) -> dict:
    with database(request).transaction() as connection:
        return reports.purchase_summary(connection, org_id=org_id, user_id=identity["user"]["id"])


@router.get("/reports/ar-ap")
def report_ar_ap(org_id: str, request: Request,
                 identity: dict = Depends(current_identity)) -> dict:
    with database(request).transaction() as connection:
        return reports.ar_ap(connection, org_id=org_id, user_id=identity["user"]["id"])


@router.get("/reports/reconcile")
def report_reconcile(org_id: str, request: Request,
                     identity: dict = Depends(current_identity)) -> dict:
    with database(request).transaction() as connection:
        return reports.reconcile(connection, org_id=org_id, user_id=identity["user"]["id"])


@router.get("/reports/stock/export")
def export_stock_balance(org_id: str, request: Request,
                         identity: dict = Depends(current_identity)) -> Response:
    with database(request).transaction() as connection:
        content, filename = reports.export_stock_balance_xlsx(
            connection, org_id=org_id, user_id=identity["user"]["id"],
        )
    return Response(
        content=content,
        media_type="application/vnd.openxmlformats-officedocument.spreadsheetml.sheet",
        headers={"Content-Disposition": f'attachment; filename="{filename}"'},
    )


@router.get("/audit")
def audit_entries(org_id: str, request: Request, limit: int = 200,
                  identity: dict = Depends(current_identity)) -> list[dict]:
    with database(request).transaction() as connection:
        return reports.audit_entries(connection, org_id=org_id, user_id=identity["user"]["id"],
                                     limit=limit)
