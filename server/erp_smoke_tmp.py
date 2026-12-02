"""临时冒烟脚本（验证阶段之外的轻量自检）：迁移 + ERP 全链在临时 SQLite 上跑一遍。

不属于仓库交付物，仅本会话自检用；运行后即弃。
"""
from __future__ import annotations

import sys
import tempfile
from pathlib import Path

SERVER = Path(__file__).resolve().parent
sys.path.insert(0, str(SERVER))

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

tmp = Path(tempfile.mkdtemp(prefix="erp-smoke-"))
from app.multitenant.db import Database  # noqa: E402

database = Database(f"sqlite:///{tmp.joinpath('mt.db').as_posix()}", busy_timeout_ms=30_000)
database.migrate()
print("[OK] migrate 012_erp_mvp")

from app.ecosystem.db import migrate_ecosystem  # noqa: E402
import sqlite3  # noqa: E402

with sqlite3.connect(tmp.joinpath("mt.db")) as raw:
    migrate_ecosystem(raw)

from app.multitenant.auth import AuthService  # noqa: E402
from app.ecosystem.service import current_agreements  # noqa: E402
from app.errors import ApiError  # noqa: E402
from app.erp import inventory, master, orders, payments, permissions, reports  # noqa: E402

with database.connection() as connection:
    agreements = [
        {"code": a["code"], "version": a["version"]}
        for a in current_agreements(connection, "register")
    ]
result = AuthService(database, privacy_salt="s", mail_mode="sandbox").register(
    email="owner@example.invalid", password="SmokeOnly-Throwaway-2026", org_name="Org",
    device_name="t", client_ip="127.0.0.1", base_url="http://127.0.0.1", agreements=agreements,
)
org, admin = result["org"]["id"], result["user"]["id"]
print("[OK] register owner")

with database.transaction() as connection:
    customer = master.create_master(connection, org_id=org, user_id=admin, kind="customer",
                                    code="C1", name="客户")
    product = master.create_master(connection, org_id=org, user_id=admin, kind="product",
                                   code="SKU1", name="商品", tax_rate_bp=1300,
                                   opening_qty_milli=100_000)
    order = orders.create_order(
        connection, org_id=org, user_id=admin, kind="sales", party_id=customer["id"],
        items=[{"product_id": product["id"], "qty_milli": 10_000,
                "price_minor": 10_000, "tax_rate_bp": 1300}],
    )
    try:
        orders.close_order(connection, org_id=org, user_id=admin, order_id=order["id"])
        raise SystemExit("[FAIL] 非法迁移未被拒绝")
    except ApiError as exc:
        assert exc.code == "ORDER_TRANSITION_ILLEGAL"
    orders.confirm_order(connection, org_id=org, user_id=admin, order_id=order["id"])
    orders.move_order(connection, org_id=org, user_id=admin, order_id=order["id"],
                      lines=[{"product_id": product["id"], "qty_milli": 10_000}])
    assert inventory.current_qty(connection, org, product["id"]) == 90_000
    total = order["total_minor"]
    pay = payments.post_payment(connection, org_id=org, user_id=admin,
                                order_id=order["id"], amount_minor=total)
    assert pay["order_status"] == "settled"
    rev = payments.reverse_payment(connection, org_id=org, user_id=admin,
                                   payment_id=pay["payment"]["id"])
    assert rev["order_status"] == "shipped"
    rec = reports.reconcile(connection, org_id=org, user_id=admin)
    assert rec["reconciled"], rec
    entries = reports.audit_entries(connection, org_id=org, user_id=admin, limit=100)
    assert len(entries) >= 6
    content, name = reports.export_stock_balance_xlsx(connection, org_id=org, user_id=admin)
    assert content[:2] == b"PK" and name == "stock-balance.xlsx"
print("[OK] 全链：主数据→订单→出库→核销→红冲→对平0→审计→xlsx")

# AC-05 并发
import threading  # noqa: E402

with database.transaction() as connection:
    inventory.post_document(connection, org_id=org, user_id=admin, kind="inbound",
                            lines=[{"product_id": product["id"], "qty_milli": 10_000}])
ok: list[int] = []
bad: list[int] = []

def attempt() -> None:
    try:
        with database.transaction() as connection:
            inventory.post_document(connection, org_id=org, user_id=admin, kind="outbound",
                                    lines=[{"product_id": product["id"], "qty_milli": 1_000}])
        ok.append(1)
    except ApiError:
        bad.append(1)

threads = [threading.Thread(target=attempt) for _ in range(100)]
for t in threads:
    t.start()
for t in threads:
    t.join(timeout=120)
assert len(ok) == 10 and len(bad) == 90, (len(ok), len(bad))
print("[OK] 100 并发抢 10 件恰 10 成功")
database.close()
print("SMOKE_PASS")
