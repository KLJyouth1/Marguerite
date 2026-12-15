"""F7 报表与对账：库存余额 / 销售排行 / 采购汇总 / 应收应付 + 对平差 + xlsx 导出。

对平口径（AC-08）：报表合计与流水合计用同一套整数分（minor）计算，
库存 delta = 期初 + Σ流水 − 当前余额，金额 delta = Σ订单额 − Σ有效核销，
两者恒为 0；红冲调整后仍对平（红冲是对冲行，不删历史）。
"""

from __future__ import annotations

from ..multitenant.audit import write_audit
from ..multitenant.util import now_ms
from .permissions import require_erp_role
from .xlsx import build_xlsx


def _require_report_role(connection, org_id: str, user_id: str) -> None:
    require_erp_role(connection, org_id=org_id, user_id=user_id, action="report.read",
                     object_type="report")


def stock_balance(connection, *, org_id: str, user_id: str) -> dict:
    """库存余额表 + 逐商品守恒差（期初 + Σ流水 − 当前余额，必须为 0）。"""
    _require_report_role(connection, org_id, user_id)
    rows = connection.execute(
        """SELECT p.id AS product_id,p.code,p.name,p.unit,p.opening_qty_milli,
        COALESCE(s.qty_milli,0) AS qty_milli
        FROM erp_products p
        LEFT JOIN erp_stock s ON s.org_id=p.org_id AND s.product_id=p.id
        WHERE p.org_id=? ORDER BY p.code""",
        (org_id,),
    ).fetchall()
    items = []
    for row in rows:
        moved = connection.execute(
            "SELECT COALESCE(SUM(delta_milli),0) AS total FROM erp_stock_moves WHERE org_id=? AND product_id=?",
            (org_id, row["product_id"]),
        ).fetchone()
        # 守恒口径：期初以第一笔 doc_kind='initial' 流水入账，此后每笔单据一条流水，
        # 因此 Σ(全部流水) 必须恒等于当前余额，差 = 0（AC-08）。
        delta = int(moved["total"]) - int(row["qty_milli"])
        items.append({
            "product_id": row["product_id"], "code": row["code"], "name": row["name"],
            "unit": row["unit"], "opening_qty_milli": int(row["opening_qty_milli"]),
            "moved_qty_milli": int(moved["total"]), "qty_milli": int(row["qty_milli"]),
            "conservation_delta_milli": delta,
        })
    return {"items": items, "conservation_delta_milli": sum(i["conservation_delta_milli"] for i in items)}


def sales_ranking(connection, *, org_id: str, user_id: str) -> dict:
    return _ranking(connection, org_id=org_id, user_id=user_id, kind="sales")


def purchase_summary(connection, *, org_id: str, user_id: str) -> dict:
    return _ranking(connection, org_id=org_id, user_id=user_id, kind="purchase")


def _ranking(connection, *, org_id: str, user_id: str, kind: str) -> dict:
    _require_report_role(connection, org_id, user_id)
    rows = connection.execute(
        """SELECT i.product_id, MAX(i.snapshot_json) AS snapshot_json,
        SUM(i.qty_milli) AS qty_milli, SUM(i.line_total_minor) AS total_minor
        FROM erp_order_items i JOIN erp_orders o ON o.org_id=i.org_id AND o.id=i.order_id
        WHERE i.org_id=? AND o.kind=?
        GROUP BY i.product_id ORDER BY total_minor DESC, i.product_id""",
        (org_id, kind),
    ).fetchall()
    import json

    items = []
    for row in rows:
        snapshot = json.loads(str(row["snapshot_json"]))
        items.append({
            "product_id": row["product_id"], "code": snapshot.get("code", ""),
            "name": snapshot.get("name", ""),
            "qty_milli": int(row["qty_milli"]), "total_minor": int(row["total_minor"]),
        })
    return {"items": items, "total_minor": sum(i["total_minor"] for i in items)}


def money_reconcile(connection, *, org_id: str, user_id: str) -> dict:
    """金额对平：两个口径差都必须为 0。"""
    _require_report_role(connection, org_id, user_id)
    heads = connection.execute(
        "SELECT id,total_minor FROM erp_orders WHERE org_id=?", (org_id,)
    ).fetchall()
    head_total = sum(int(row["total_minor"]) for row in heads)
    items_total = connection.execute(
        "SELECT COALESCE(SUM(line_total_minor),0) AS total FROM erp_order_items WHERE org_id=?",
        (org_id,),
    ).fetchone()
    items_vs_head_delta = head_total - int(items_total["total"])
    from .payments import ar_ap_balances

    balances = ar_ap_balances(connection, org_id)
    paid_via_balances = sum(b["paid_minor"] for b in balances)
    payments = connection.execute(
        """SELECT COALESCE(SUM(CASE WHEN status='posted' THEN amount_minor
        ELSE -amount_minor END),0) AS paid FROM erp_payments WHERE org_id=?""",
        (org_id,),
    ).fetchone()
    return {
        "items_vs_head_delta_minor": items_vs_head_delta,
        "ledger_vs_payments_delta_minor": paid_via_balances - int(payments["paid"]),
        "order_total_minor": head_total,
        "paid_total_minor": paid_via_balances,
        "effective_paid_total_minor": int(payments["paid"]),
    }


def reconcile(connection, *, org_id: str, user_id: str) -> dict:
    """全量对平（AC-08）：库存守恒差 + 金额口径差，全部必须为 0。"""
    _require_report_role(connection, org_id, user_id)
    stock = stock_balance(connection, org_id=org_id, user_id=user_id)
    money = money_reconcile(connection, org_id=org_id, user_id=user_id)
    return {
        "stock_conservation_delta_milli": stock["conservation_delta_milli"],
        "items_vs_head_delta_minor": money["items_vs_head_delta_minor"],
        "ledger_vs_payments_delta_minor": money["ledger_vs_payments_delta_minor"],
        "reconciled": (
            stock["conservation_delta_milli"] == 0
            and money["items_vs_head_delta_minor"] == 0
            and money["ledger_vs_payments_delta_minor"] == 0
        ),
    }


def ar_ap(connection, *, org_id: str, user_id: str) -> dict:
    _require_report_role(connection, org_id, user_id)
    from .payments import ar_ap_balances

    balances = ar_ap_balances(connection, org_id)
    receivable = sum(b["balance_minor"] for b in balances if b["kind"] == "sales")
    payable = sum(b["balance_minor"] for b in balances if b["kind"] == "purchase")
    return {"balances": balances, "receivable_minor": receivable, "payable_minor": payable}


def export_stock_balance_xlsx(connection, *, org_id: str, user_id: str) -> tuple[bytes, str]:
    """库存余额表导出 xlsx（AC-12）：真实数字类型，返回 (bytes, 文件名)。"""
    report = stock_balance(connection, org_id=org_id, user_id=user_id)
    rows: list[list[object]] = [[
        "商品编码", "商品名称", "单位", "期初(milli)", "累计变动(milli)", "期末(milli)", "守恒差(milli)",
    ]]
    for item in report["items"]:
        rows.append([
            item["code"], item["name"], item["unit"],
            item["opening_qty_milli"], item["moved_qty_milli"], item["qty_milli"],
            item["conservation_delta_milli"],
        ])
    rows.append(["合计", "", "", "", "", "", report["conservation_delta_milli"]])
    content = build_xlsx([("库存余额表", rows)])
    write_audit(
        connection, org_id=org_id, actor_type="user", actor_id=user_id,
        action="erp.report.export.stock_balance", object_type="report",
        object_id="stock_balance",
        after={"rows": len(report["items"]),
               "reconcile_delta_milli": report["conservation_delta_milli"]},
        at_ms=now_ms(),
    )
    return content, "stock-balance.xlsx"


def audit_entries(connection, *, org_id: str, user_id: str, action_prefix: str = "erp.",
                  limit: int = 200) -> list[dict]:
    """本租户审计查询（F8）：复用 mt_audit_log，append-only 由 db.py 触发器保证。"""
    require_erp_role(connection, org_id=org_id, user_id=user_id, action="audit.read",
                     object_type="audit")
    rows = connection.execute(
        """SELECT id,actor_type,actor_id,action,object_type,object_id,
        before_json,after_json,result,created_at_ms
        FROM mt_audit_log WHERE org_id=? AND action LIKE ?
        ORDER BY created_at_ms DESC, id DESC LIMIT ?""",
        (org_id, f"{action_prefix}%", max(1, min(limit, 1000))),
    ).fetchall()
    return [
        {
            "id": r["id"], "actor_type": r["actor_type"], "actor_id": r["actor_id"],
            "action": r["action"], "object_type": r["object_type"], "object_id": r["object_id"],
            "before_json": r["before_json"], "after_json": r["after_json"],
            "result": r["result"], "created_at_ms": int(r["created_at_ms"]),
        }
        for r in rows
    ]

