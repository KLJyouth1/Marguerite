"""桌面端已购商品接口：activation Bearer → 站点账号 → 生态权益。"""
from __future__ import annotations

from app.db import connect
from app.desktop_license import token_hash

RAW_TOKEN = "desktop-purchases-token-0123456789abcdef"
PASSWORD = "correct horse battery"


def _register(client, email: str) -> str:
    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    response = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": "Purchases Org",
        "device_name": "pytest", "agreements": agreements,
    })
    assert response.status_code == 201, response.text
    return response.json()["user"]["id"]


def _seed_token(client, user_id: str | None) -> None:
    with connect(client.app.state.settings.database_url) as connection:
        connection.execute(
            "INSERT INTO license_users (id,email,password_hash,created_at,mt_user_id) VALUES (?,?,NULL,?,?)",
            ("purchases-user", "purchases@example.com", "2026-11-22T10:00:00+08:00", user_id),
        )
        connection.execute(
            "INSERT INTO activation_tokens (id,user_id,created_at,revoked_at) VALUES (?,?,?,NULL)",
            (token_hash(RAW_TOKEN), "purchases-user", "2026-11-22T10:00:00+08:00"),
        )
        connection.commit()


def test_purchases_requires_token(client):
    response = client.get("/api/license/desktop/purchases")
    assert response.status_code == 401, response.text


def test_purchases_returns_sync_payload_for_linked_account(client):
    user_id = _register(client, "purchases-linked@example.com")
    _seed_token(client, user_id)
    response = client.get(
        "/api/license/desktop/purchases",
        headers={"Authorization": f"Bearer {RAW_TOKEN}"},
    )
    assert response.status_code == 200, response.text
    body = response.json()
    assert body["schema"] == "marguerite.desktop-sync/v1"
    assert body["install_queue"] == []
    assert body["wallet"]["points"] >= 0


def test_purchases_rejects_unlinked_license(client):
    _seed_token(client, None)
    response = client.get(
        "/api/license/desktop/purchases",
        headers={"Authorization": f"Bearer {RAW_TOKEN}"},
    )
    assert response.status_code == 409, response.text
    assert response.json()["code"] == "ACCOUNT_NOT_LINKED"
