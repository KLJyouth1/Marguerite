"""F6/F7/F8 验收：对平差 0.00（AC-08）、审计（AC-09）、xlsx 导出（AC-12）、红冲。"""

from __future__ import annotations

import sqlite3
import xml.etree.ElementTree as ET
import zipfile
from io import BytesIO

import pytest

from app.errors import ApiError
from app.erp import inventory, master, orders, payments, reports


def _seed(db, opening_milli: int = 50_000):
    from tests.erp.conftest import register

    result = register(db)
    org, admin = result["org"]["id"], result["user"]["id"]
    with db.transaction() as connection:
        customer = master.create_master(connection, org_id=org, user_id=admin,
                                        kind="customer", code="C-1", name="客户")
        product = master.create_master(connection, org_id=org, user_id=admin, kind="product",
                                       code="SKU-R", name="商品", opening_qty_milli=opening_milli)
    return {"org": org, "admin": admin, "customer": customer, "product": product}


def _full_sales_chain(db, seeded) -> tuple[str, int]:
    org, admin, product = seeded["org"], seeded["admin"], seeded["product"]
    with db.transaction() as connection:
        order = orders.create_order(
            connection, org_id=org, user_id=admin, kind="sales", party_id=seeded["customer"]["id"],
            items=[{"product_id": product["id"], "qty_milli": 10_000,
                    "price_minor": 10_000, "tax_rate_bp": 1300}],
        )
        orders.confirm_order(connection, org_id=org, user_id=admin, order_id=order["id"])
        orders.move_order(connection, org_id=org, user_id=admin, order_id=order["id"],
                          lines=[{"product_id": product["id"], "qty_milli": 10_000}])
    return order["id"], order["total_minor"]


def test_reconcile_delta_zero_before_and_after_reversal(db) -> None:
    """AC-08：月结对平差 = 0.00；红冲一笔后仍对平。"""
    seeded = _seed(db)
    org, admin = seeded["org"], seeded["admin"]
    order_id, total = _full_sales_chain(db, seeded)
    with db.transaction() as connection:
        before = reports.reconcile(connection, org_id=org, user_id=admin)
        assert before["reconciled"] is True
        payment = payments.post_payment(connection, org_id=org, user_id=admin,
                                        order_id=order_id, amount_minor=total)
        assert payment["order_status"] == "settled"
        mid = reports.reconcile(connection, org_id=org, user_id=admin)
        assert mid["reconciled"] is True
        reversal = payments.reverse_payment(connection, org_id=org, user_id=admin,
                                            payment_id=payment["payment"]["id"],
                                            memo="录错金额红冲")
        # 回退到出库完成态（红冲回退边），余额恢复全额
        assert reversal["order_status"] == "shipped"
        assert reversal["balance_minor"] == total
        after = reports.reconcile(connection, org_id=org, user_id=admin)
        assert after["reconciled"] is True
        # 历史不动：posted 原行 + reversal 对冲行各一条
        rows = connection.execute(
            "SELECT status,amount_minor FROM erp_payments WHERE org_id=? AND order_id=? ORDER BY created_at_ms",
            (org, order_id),
        ).fetchall()
        assert [(r["status"], int(r["amount_minor"])) for r in rows] == [
            ("posted", total), ("reversal", total),
        ]


def test_payment_over_balance_rejected_and_double_reverse_rejected(db) -> None:
    seeded = _seed(db)
    org, admin = seeded["org"], seeded["admin"]
    order_id, total = _full_sales_chain(db, seeded)
    with db.transaction() as connection:
        with pytest.raises(ApiError) as over:
            payments.post_payment(connection, org_id=org, user_id=admin,
                                  order_id=order_id, amount_minor=total + 1)
        assert over.value.code == "PAYMENT_EXCEEDS_BALANCE"
        payment = payments.post_payment(connection, org_id=org, user_id=admin,
                                        order_id=order_id, amount_minor=total)
        with pytest.raises(ApiError) as double:
            payments.post_payment(connection, org_id=org, user_id=admin,
                                  order_id=order_id, amount_minor=1)
        assert double.value.code == "PAYMENT_EXCEEDS_BALANCE"
        payments.reverse_payment(connection, org_id=org, user_id=admin,
                                 payment_id=payment["payment"]["id"])
        with pytest.raises(ApiError) as again:
            payments.reverse_payment(connection, org_id=org, user_id=admin,
                                     payment_id=payment["payment"]["id"])
        assert again.value.code == "PAYMENT_ALREADY_REVERSED"


def test_ar_ap_balances_match_effective_paid(db) -> None:
    seeded = _seed(db)
    org, admin = seeded["org"], seeded["admin"]
    order_id, total = _full_sales_chain(db, seeded)
    with db.transaction() as connection:
        payments.post_payment(connection, org_id=org, user_id=admin,
                              order_id=order_id, amount_minor=total // 4)
        report = reports.ar_ap(connection, org_id=org, user_id=admin)
        balance = next(b for b in report["balances"] if b["order_id"] == order_id)
        assert balance["paid_minor"] == total // 4
        assert balance["balance_minor"] == total - total // 4
        assert report["receivable_minor"] == total - total // 4


def test_audit_coverage_and_append_only(db) -> None:
    """AC-09：关键操作 100% 留痕；业务角色不可读审计；日志层 append-only。"""
    seeded = _seed(db)
    org, admin, product = seeded["org"], seeded["admin"], seeded["product"]
    with db.transaction() as connection:
        master.update_master(connection, org_id=org, user_id=admin, kind="product",
                             item_id=product["id"], name="改名")
        inventory.post_document(connection, org_id=org, user_id=admin, kind="inbound",
                                lines=[{"product_id": product["id"], "qty_milli": 1_000}])
        order = orders.create_order(
            connection, org_id=org, user_id=admin, kind="sales", party_id=seeded["customer"]["id"],
            items=[{"product_id": product["id"], "qty_milli": 1_000,
                    "price_minor": 100, "tax_rate_bp": 0}],
        )
        orders.confirm_order(connection, org_id=org, user_id=admin, order_id=order["id"])
        # 付款流水也要有行：DELETE 负例才真正踩到 append-only 触发器
        # （BEFORE DELETE 逐行触发，空表 DELETE 不会触发任何触发器）。
        orders.move_order(connection, org_id=org, user_id=admin, order_id=order["id"],
                          lines=[{"product_id": product["id"], "qty_milli": 1_000}])
        payments.post_payment(connection, org_id=org, user_id=admin,
                              order_id=order["id"], amount_minor=order["total_minor"])
        entries = reports.audit_entries(connection, org_id=org, user_id=admin, limit=500)
        actions = {e["action"] for e in entries}
        assert {
            "erp.master.update.product", "erp.stock.document.inbound",
            "erp.order.create.sales", "erp.order.transition.sales",
        } <= actions
        # 业务角色（销售）读审计 → 403（矩阵：审计日志仅 admin 可读、finance 读）
        from app.multitenant.util import now_ms

        sales_user_id = f"u_sales_{now_ms()}"
        connection.execute(
            """INSERT INTO mt_users(id,email,password_hash,email_verified_at_ms,status,
            display_name,avatar,created_at_ms,updated_at_ms)
            VALUES(?,?,?,NULL,'active','','',?,?)""",
            (sales_user_id, f"sa-{sales_user_id}@example.invalid", "x", now_ms(), now_ms()),
        )
        connection.execute(
            "INSERT INTO mt_memberships(org_id,user_id,role,created_at_ms) VALUES(?,?,'member',?)",
            (org, sales_user_id, now_ms()),
        )
        connection.execute(
            "INSERT INTO erp_members(org_id,user_id,role,created_at_ms) VALUES(?,?,'sales',?)",
            (org, sales_user_id, now_ms()),
        )
        with pytest.raises(ApiError) as denied:
            reports.audit_entries(connection, org_id=org, user_id=sales_user_id)
        assert denied.value.status_code == 403
    # append-only：UPDATE / DELETE 审计与付款流水被触发器拒绝。必须在上面的
    # 写事务提交之后用旁路连接验证：事务仍持写锁时旁路写只会撞 BUSY
    # （database is locked），踩不到触发器，验不到 append-only 本身。
    path = str(db.url).removeprefix("sqlite:///")
    with sqlite3.connect(path) as raw:
        with pytest.raises(sqlite3.IntegrityError):
            raw.execute("UPDATE mt_audit_log SET action='tampered' WHERE org_id=?", (org,))
        with pytest.raises(sqlite3.IntegrityError):
            raw.execute("DELETE FROM erp_payments WHERE org_id=?", (org,))


def test_stock_balance_xlsx_numeric_cells(db) -> None:
    """AC-12：导出 xlsx 为真实数字类型单元格（PRD-⑥ 口径），zip 结构合规。"""
    seeded = _seed(db, opening_milli=7_000)
    org, admin = seeded["org"], seeded["admin"]
    with db.transaction() as connection:
        content, filename = reports.export_stock_balance_xlsx(
            connection, org_id=org, user_id=admin,
        )
    assert filename == "stock-balance.xlsx"
    with zipfile.ZipFile(BytesIO(content)) as archive:
        assert "xl/workbook.xml" in archive.namelist()
        sheet = ET.fromstring(archive.read("xl/worksheets/sheet1.xml"))
    ns = {"m": "http://schemas.openxmlformats.org/spreadsheetml/2006/main"}
    first_data_row = sheet.findall(".//m:row", ns)[1]
    numeric_cell = first_data_row.findall("m:c", ns)[3]
    assert numeric_cell.get("t") is None, "数量列必须是数值类型（无 t 属性）"
    assert numeric_cell.find("m:v", ns) is not None
    assert int(float(numeric_cell.find("m:v", ns).text)) == 7_000
