"""ERP 包：多租户 ERP MVP（docs/prd/2026-11-17-erp-mvp.md F1–F8）。

分层：permissions/master/inventory/orders/payments/reports 是纯服务层
（事务内连接由调用方传入），api.py 是 FastAPI 薄壳；迁移在
``migrations/012_erp_mvp.sql``，由 ``app.multitenant.db`` 统一执行。
"""

from __future__ import annotations


def ledger_order(connection) -> str:
    """append-only 流水的确定性排序子句（守恒链 / 状态机留痕 / 收付款）。

    created_at_ms 同毫秒并列时必须有决胜键，否则 uuid id 会把流水顺序打乱，
    「每笔前后值可追溯」就断了。SQLite 用 rowid（插入序）；MySQL/PostgreSQL
    没有 rowid，沿用 id（与既有行为一致，不引入方言外语法）。
    """
    dialect = getattr(connection, "dialect", "sqlite")
    tie = "rowid" if dialect == "sqlite" else "id"
    return f" ORDER BY created_at_ms, {tie}"
