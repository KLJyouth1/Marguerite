"""ERP 包：多租户 ERP MVP（docs/prd/2026-11-17-erp-mvp.md F1–F8）。

分层：permissions/master/inventory/orders/payments/reports 是纯服务层
（事务内连接由调用方传入），api.py 是 FastAPI 薄壳；迁移在
``migrations/012_erp_mvp.sql``，由 ``app.multitenant.db`` 统一执行。
"""
