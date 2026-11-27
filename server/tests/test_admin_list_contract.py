"""三套后台（/admin、/gateway、/market-admin）列表契约一致性测试。

锁住三件事：
1. 分页参数统一：limit/offset + page/page_size 别名，非法值统一 422 LIST_PAGINATION_INVALID；
2. 状态过滤统一白名单，非法值统一 422 STATUS_INVALID；
3. 未登录/无权限/写操作的错误体与鉴权通道（会话 cookie 与 Bearer 管理令牌）一致。
"""
from __future__ import annotations

import sqlite3

import pytest

ADMIN = {"Authorization": "Bearer test-admin-token"}

LIST_ENDPOINTS = [
    "/api/admin/billing/orgs",
    "/api/admin/billing/orders",
    "/api/admin/billing/coupons",
    "/api/admin/billing/trials",
    "/api/admin/billing/audit",
    "/api/gateway/admin/channels",
    "/api/gateway/admin/audit",
    "/api/market/admin/products",
    "/api/market/admin/queue",
    "/api/market/admin/appeals",
]


def _database(client) -> str:
    return client.app.state.settings.database_url.removeprefix("sqlite:///")


def test_invalid_pagination_is_rejected_uniformly(client, auth_headers):
    for path in LIST_ENDPOINTS:
        for query in ("limit=0", "limit=501", "offset=-1", "page=0", "limit=2&page_size=3"):
            response = client.get(f"{path}?{query}", headers=auth_headers)
            assert response.status_code == 422, (path, query, response.text)
            body = response.json()
            assert body["ok"] is False, (path, query, body)
            assert body["code"] == "LIST_PAGINATION_INVALID", (path, query, body)


def test_gateway_keys_share_pagination_contract(client, auth_headers):
    response = client.get("/api/gateway/admin/keys?org_id=x&limit=0", headers=auth_headers)
    assert response.status_code == 422
    assert response.json()["code"] == "LIST_PAGINATION_INVALID"


def test_pagination_headers_and_page_alias(client, auth_headers):
    with sqlite3.connect(_database(client)) as connection:
        for index in range(3):
            connection.execute(
                "INSERT INTO mt_orgs(id,name,status,created_at_ms,updated_at_ms) VALUES(?,?,?,?,?)",
                (f"org-{index}", f"组织 {index}", "active", 1000 + index, 1000 + index),
            )
        connection.commit()
    first = client.get("/api/admin/billing/orgs?limit=1", headers=auth_headers)
    assert first.status_code == 200
    assert len(first.json()) == 1
    assert first.headers["X-Total-Count"] == "3"
    assert first.headers["X-Limit"] == "1"
    assert first.headers["X-Offset"] == "0"

    second = client.get("/api/admin/billing/orgs?page=2&page_size=1", headers=auth_headers)
    assert second.status_code == 200
    assert second.headers["X-Offset"] == "1"
    assert len(second.json()) == 1
    assert second.json()[0]["id"] != first.json()[0]["id"]


def test_status_filters_are_validated(client, auth_headers):
    cases = [
        ("/api/admin/billing/orders?status=bogus", "STATUS_INVALID"),
        ("/api/market/admin/products?status=bogus", "STATUS_INVALID"),
        ("/api/market/admin/queue?status=bogus", "STATUS_INVALID"),
        ("/api/market/admin/appeals?status=bogus", "STATUS_INVALID"),
        ("/api/market/admin/orders?status=bogus", "STATUS_INVALID"),
    ]
    for path, code in cases:
        response = client.get(path, headers=auth_headers)
        assert response.status_code == 422, (path, response.text)
        assert response.json()["code"] == code, (path, response.json())

    assert client.get("/api/admin/billing/orders?status=paid", headers=auth_headers).status_code == 200
    assert client.get("/api/market/admin/products?status=published", headers=auth_headers).status_code == 200
    assert client.get("/api/market/admin/appeals?status=accepted", headers=auth_headers).status_code == 200


@pytest.mark.parametrize("path", [
    "/api/admin/billing/orgs",
    "/api/gateway/admin/channels",
    "/api/market/admin/products",
])
def test_unauthorized_error_shape_is_identical(client, path):
    response = client.get(path)
    assert response.status_code == 401
    body = response.json()
    assert body["ok"] is False
    assert body["code"] == "UNAUTHORIZED"
    assert body["error"]


def test_session_cookie_and_bearer_are_both_accepted(client):
    assert client.get("/api/admin/billing/orgs", headers=ADMIN).status_code == 200
    pending = client.post("/api/admin/login", json={"password": "test-password"})
    assert pending.status_code == 200
    verified = client.post(
        "/api/admin/login/key", json={"key": client.app.state.test_admin_key},
        headers={"X-Admin-CSRF": pending.json()["csrf_token"]},
    )
    assert verified.status_code == 200, verified.text
    assert client.get("/api/admin/billing/orgs").status_code == 200
    assert client.get("/api/gateway/admin/channels").status_code == 200
    assert client.get("/api/market/admin/products").status_code == 200

    created = client.post(
        "/api/admin/billing/coupons",
        headers=ADMIN,
        json={
            "code": "BEARER10", "name": "Bearer 写操作", "kind": "amount", "value": 100,
            "valid_from_ms": 1000, "valid_to_ms": 9_999_999_999_999,
        },
    )
    assert created.status_code == 200, created.text


def test_market_admin_pagination_actually_limits(client, auth_headers):
    author = client.post("/api/market/authors", json={
        "kind": "individual",
        "display_name": "分页作者",
        "legal_name": "李四",
        "contact_email": "paging@example.invalid",
        "id_type": "id_card",
        "id_last4": "5678",
        "payout_ref": "alipay:lisi",
    })
    assert author.status_code == 201, author.text
    token = author.json()["author_token"]
    for index in range(2):
        created = client.post(
            "/api/market/products",
            headers={"Authorization": f"Bearer {token}"},
            json={"slot": "skill", "title": f"分页商品 {index}", "summary": "分页用例"},
        )
        assert created.status_code == 201, created.text

    first = client.get("/api/market/admin/products?status=draft&limit=1", headers=auth_headers)
    assert first.status_code == 200
    assert len(first.json()["items"]) == 1
    assert first.headers["X-Total-Count"] == "2"

    second = client.get("/api/market/admin/products?status=draft&offset=1&limit=1", headers=auth_headers)
    assert second.status_code == 200
    assert second.headers["X-Offset"] == "1"
    assert second.json()["items"][0]["product"]["id"] != first.json()["items"][0]["product"]["id"]
