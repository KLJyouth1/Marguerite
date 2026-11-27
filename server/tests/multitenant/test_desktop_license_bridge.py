from __future__ import annotations

import os

from app.billing import accounts
from app.multitenant.payments import PaymentService, SandboxProvider

from .conftest import PASSWORD

SECRET = "test-sandbox-secret"


def _register(client):
    response = client.post("/api/v1/auth/register", json={
        "email": "desktop-bridge@example.invalid",
        "password": PASSWORD,
        "org_name": "Desktop Bridge",
        "device_name": "pytest-browser",
        "agreements": [
            {"code": item["code"], "version": item["version"]}
            for item in client.get("/api/eco/agreements?context=register").json()["items"]
        ],
    })
    assert response.status_code == 201, response.text
    return response.json()


def test_desktop_store_and_balance_purchase(mt_client):
    identity = _register(mt_client)
    org_id = identity["memberships"][0]["org_id"]
    csrf = {"X-CSRF-Token": identity["csrf_token"]}

    started = mt_client.post("/api/license/device/start", json={"client_name": "pytest-store"})
    assert started.status_code == 200, started.text
    challenge = started.json()
    approved = mt_client.post("/api/v1/desktop/approve", json={
        "user_code": challenge["user_code"], "org_id": org_id, "action": "approve",
    }, headers=csrf)
    assert approved.status_code == 200, approved.text
    issued = mt_client.post("/api/license/device/poll", json={"device_code": challenge["device_code"]})
    assert issued.status_code == 200, issued.text
    token = issued.json()["access_token"]
    headers = {"Authorization": f"Bearer {token}"}

    db = mt_client.app.state.gateway_db
    with db.transaction() as connection:
        accounts.topup(
            connection, org_id=org_id, amount_minor=10_000,
            idempotency_key="desktop-store-topup", actor_type="system", actor_id="pytest",
        )

    store = mt_client.get("/api/license/desktop/store", headers=headers)
    assert store.status_code == 200, store.text
    payload = store.json()
    assert payload["balance"] == {"available_minor": 10_000, "currency": "CNY"}
    assert [plan["code"] for plan in payload["plans"]] == ["cloud_starter", "cloud_pro"]
    assert payload["methods"][0] == {"id": "balance", "label": "账户余额", "enabled": True}
    assert payload["methods"][1]["enabled"] is False
    assert payload["current"]["tier_id"] == "personal_noncommercial"

    order = mt_client.post("/api/license/desktop/orders", headers=headers, json={
        "plan_code": "cloud_starter", "method": "balance", "idempotency_key": "desktop-balance-1",
    })
    assert order.status_code == 200, order.text
    result = order.json()
    assert result["order"]["status"] == "paid"
    assert result["order"]["provider"] == "balance"
    assert result["order"]["amount_minor"] == 3_900
    assert result["order"]["balance_applied_minor"] == 3_900
    assert result["order"]["payable_minor"] == 0
    assert result["balance"]["available_minor"] == 6_100
    assert result["current"]["tier_id"] == "personal_commercial"

    replay = mt_client.post("/api/license/desktop/orders", headers=headers, json={
        "plan_code": "cloud_starter", "method": "balance", "idempotency_key": "desktop-balance-1",
    })
    assert replay.status_code == 200, replay.text
    assert replay.json()["order"]["id"] == result["order"]["id"]
    assert replay.json()["balance"]["available_minor"] == 6_100

    refreshed = mt_client.get("/api/license/entitlement", headers=headers)
    assert refreshed.status_code == 200, refreshed.text
    assert refreshed.json()["entitlement"]["tier"] == "personal_commercial"

    rejected = mt_client.post("/api/license/desktop/orders", headers=headers, json={
        "plan_code": "cloud_pro", "method": "wechat", "idempotency_key": "desktop-wechat-1",
    })
    assert rejected.status_code == 422, rejected.text


def test_device_login_issues_scoped_license_and_purchase_upgrades_it(mt_client):
    identity = _register(mt_client)
    user_id = identity["user"]["id"]
    org_id = identity["memberships"][0]["org_id"]
    csrf = {"X-CSRF-Token": identity["csrf_token"]}

    started = mt_client.post("/api/license/device/start", json={"client_name": "pytest-desktop"})
    assert started.status_code == 200, started.text
    challenge = started.json()
    assert "/account/?device=" in challenge["verification_uri"]
    code = challenge["device_code"]
    user_code = challenge["user_code"]

    pending = mt_client.post("/api/license/device/poll", json={"device_code": code})
    assert pending.status_code == 400
    assert pending.json()["code"] == "AUTHORIZATION_PENDING"

    approved = mt_client.post("/api/v1/desktop/approve", json={
        "user_code": user_code, "org_id": org_id, "action": "approve",
    }, headers=csrf)
    assert approved.status_code == 200, approved.text
    assert approved.json()["status"] == "approved"
    assert approved.json()["tier"] == "personal_noncommercial"

    token = mt_client.post("/api/license/device/poll", json={"device_code": code})
    assert token.status_code == 200, token.text
    issued = token.json()
    assert issued["state"] == "active"
    assert issued["entitlement_token"]
    assert issued["access_token"]
    assert issued["license"]["tier"] == "personal_noncommercial"
    assert issued["device"]["name"] == "pytest-desktop"

    # The desktop token is a license token, not a web session.
    me = mt_client.get("/api/license/entitlement", headers={
        "Authorization": f"Bearer {issued['access_token']}",
    })
    assert me.status_code == 200, me.text
    assert me.json()["entitlement"]["tier"] == "personal_noncommercial"

    # 模型目录随权益同步：published 模型 + 档位 allowed 标记 + 倍率。
    catalog = me.json()["models_catalog"]
    assert isinstance(catalog, list) and catalog, "权益响应必须携带模型目录"
    assert all("allowed" in item and "pricing" in item for item in catalog)
    assert all(item["pricing"]["input_micros_per_mtok"] >= 0 for item in catalog)
    # personal_noncommercial 未配置任何 allowed_models → 全部上锁。
    assert all(item["allowed"] is False for item in catalog)

    devices = mt_client.get("/api/v1/desktop/devices")
    assert devices.status_code == 200, devices.text
    assert [(row["device_name"], row["revoked_at_ms"]) for row in devices.json()] == [("pytest-desktop", None)]
    device_id = devices.json()[0]["id"]

    # A paid order in the account system upgrades the same desktop license on refresh.
    db = mt_client.app.state.gateway_db
    order = PaymentService(db, sandbox_secret=SECRET).create_order(
        user_id=user_id, org_id=org_id, plan_code="cloud_starter", provider="sandbox",
        idempotency_key="desktop-upgrade", base_url="http://127.0.0.1",
    )
    headers, body = SandboxProvider(SECRET).callback(order, "desktop-upgrade-paid", "paid")
    paid = mt_client.post("/api/v1/payments/sandbox/callback", content=body, headers=headers)
    assert paid.status_code == 200, paid.text

    refreshed = mt_client.get("/api/license/entitlement", headers={
        "Authorization": f"Bearer {issued['access_token']}",
    })
    assert refreshed.status_code == 200, refreshed.text
    assert refreshed.json()["entitlement"]["tier"] == "personal_commercial"

    # 档位升级后目录放行：personal_commercial 白名单含两代对话模型。
    upgraded = {item["id"]: item["allowed"] for item in refreshed.json()["models_catalog"]}
    assert upgraded.get("marguerite-m-lite") is True
    assert "marguerite-chat-pro" not in upgraded
    assert upgraded.get("marguerite-reasoning-pro") is not True

    # 独立同步端点：与权益响应同源，供桌面端轮询。
    standalone = mt_client.get("/api/license/models/catalog", headers={
        "Authorization": f"Bearer {issued['access_token']}",
    })
    assert standalone.status_code == 200, standalone.text
    assert standalone.json()["tier_id"] == "personal_commercial"
    assert [
        (item["id"], item["allowed"]) for item in standalone.json()["models_catalog"]
    ] == [
        (item["id"], item["allowed"]) for item in refreshed.json()["models_catalog"]
    ]

    revoked = mt_client.delete(f"/api/v1/desktop/devices/{device_id}", headers=csrf)
    assert revoked.status_code == 200, revoked.text
    after = mt_client.get("/api/license/entitlement", headers={
        "Authorization": f"Bearer {issued['access_token']}",
    })
    assert after.status_code == 401
