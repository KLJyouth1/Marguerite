"""桌面设备绑定上限（2026-11-14）。

档位里的 ``max_devices`` 必须在**签发桌面 token 的那一步**生效：
到顶就拒绝，不写 desktop_devices；吊销一台旧设备后可以继续绑定。
"""
from __future__ import annotations

import os

from .conftest import PASSWORD

from app.multitenant.payments import SandboxProvider


def _buy_plan(client, org_id: str, csrf, key: str):
    order = client.post(
        f"/api/v1/orgs/{org_id}/orders",
        headers={**csrf, "Idempotency-Key": key},
        json={"plan_code": "cloud_starter", "provider": "sandbox"},
    )
    assert order.status_code == 201, order.text
    secret = os.environ.get("SANDBOX_PAYMENT_SECRET", "marguerite-sandbox-only")
    headers, body = SandboxProvider(secret).callback(order.json(), key + "-paid", "paid")
    paid = client.post("/api/v1/payments/sandbox/callback", content=body, headers=headers)
    assert paid.status_code == 200, paid.text


def _register(client):
    response = client.post("/api/v1/auth/register", json={
        "email": "device-limit@example.invalid",
        "password": PASSWORD,
        "org_name": "Device Limit",
        "device_name": "pytest-browser",
        "agreements": [
            {"code": item["code"], "version": item["version"]}
            for item in client.get("/api/eco/agreements?context=register").json()["items"]
        ],
    })
    assert response.status_code == 201, response.text
    identity = response.json()
    return identity["memberships"][0]["org_id"], {"X-CSRF-Token": identity["csrf_token"]}


def _bind(client, csrf, org_id: str, client_name: str):
    started = client.post("/api/license/device/start", json={"client_name": client_name})
    assert started.status_code == 200, started.text
    challenge = started.json()
    approved = client.post("/api/v1/desktop/approve", headers=csrf, json={
        "user_code": challenge["user_code"], "org_id": org_id, "action": "approve",
    })
    assert approved.status_code == 200, approved.text
    return client.post("/api/license/device/poll", json={"device_code": challenge["device_code"]})


def test_free_plan_allows_one_device_then_rejects_second_until_revoked(mt_client):
    org_id, csrf = _register(mt_client)

    first = _bind(mt_client, csrf, org_id, "first-desktop")
    assert first.status_code == 200, first.text

    second = _bind(mt_client, csrf, org_id, "second-desktop")
    assert second.status_code == 409, second.text
    assert second.json()["code"] == "DEVICE_LIMIT_REACHED"
    assert "1 台设备" in second.json()["error"]

    devices = mt_client.get("/api/v1/desktop/devices")
    assert devices.status_code == 200, devices.text
    assert [row["device_name"] for row in devices.json()] == ["first-desktop"]

    device_id = devices.json()[0]["id"]
    revoked = mt_client.delete(f"/api/v1/desktop/devices/{device_id}", headers=csrf)
    assert revoked.status_code == 200, revoked.text

    third = _bind(mt_client, csrf, org_id, "third-desktop")
    assert third.status_code == 200, third.text

    overview = mt_client.get("/api/v1/me/overview")
    assert overview.status_code == 200, overview.text
    org = overview.json()["orgs"][0]
    assert org["desktop_devices"] == {"bound": 1, "limit": 1}


def test_device_limit_policy_evicts_oldest_and_admin_can_revoke(mt_client, auth_headers):
    org_id, csrf = _register(mt_client)
    _buy_plan(mt_client, org_id, csrf, "device-policy-order")
    updated = mt_client.put("/api/admin/billing/plans/cloud_starter", headers=auth_headers, json={
        "price_minor": 1000, "active": True, "max_devices": 1,
        "device_limit_policy": "evict_oldest",
    })
    assert updated.status_code == 200, updated.text
    assert updated.json()["device_limit_policy"] == "evict_oldest"

    first = _bind(mt_client, csrf, org_id, "first-desktop")
    assert first.status_code == 200, first.text

    second = _bind(mt_client, csrf, org_id, "second-desktop")
    assert second.status_code == 200, second.text
    assert second.json()["evicted_device"]["device_name"] == "first-desktop"

    devices = mt_client.get("/api/v1/desktop/devices")
    active = [row for row in devices.json() if row["revoked_at_ms"] is None]
    assert [row["device_name"] for row in active] == ["second-desktop"]

    admin_list = mt_client.get(
        f"/api/admin/billing/orgs/{org_id}/devices", headers=auth_headers,
    )
    assert admin_list.status_code == 200, admin_list.text
    assert admin_list.json()["bound"] == 1
    assert admin_list.json()["limit"] == 1
    assert admin_list.json()["policy"] == "evict_oldest"

    revoked = mt_client.post(
        f"/api/admin/billing/orgs/{org_id}/devices/{active[0]['id']}/revoke",
        headers=auth_headers,
    )
    assert revoked.status_code == 200, revoked.text
    after = mt_client.get(
        f"/api/admin/billing/orgs/{org_id}/devices", headers=auth_headers,
    )
    assert after.json()["bound"] == 0
