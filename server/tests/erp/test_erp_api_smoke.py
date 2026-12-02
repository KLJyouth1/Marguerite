"""API 装配冒烟：ERP 路由挂在 /api/v1/erp 下，复用既有鉴权面。"""

from __future__ import annotations


def test_erp_routes_require_authentication(mt_client) -> None:
    unauthorized = mt_client.get("/api/v1/erp/stock", params={"org_id": "whatever"})
    assert unauthorized.status_code == 401
    write_blocked = mt_client.post(
        "/api/v1/erp/master",
        json={"org_id": "whatever", "kind": "product", "code": "X", "name": "Y"},
    )
    assert write_blocked.status_code == 401
