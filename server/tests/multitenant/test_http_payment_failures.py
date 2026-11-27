from __future__ import annotations

from app.multitenant.payments import SandboxProvider

from .test_base_url_flow import create_order, register_and_login


def paid_identity(client, email="http-paid@example.invalid"):
    _, login = register_and_login(client)
    org_id = login["memberships"][0]["org_id"]
    order = create_order(client, org_id, login["csrf_token"], "http-paid-order")
    headers, body = SandboxProvider("test-sandbox-secret").callback(order, "http-paid-event", "paid")
    response = client.post("/api/v1/payments/sandbox/callback", content=body, headers=headers)
    assert response.status_code == 200, response.text
    return login, order, response, headers, body


def entitlements(client, org_id):
    response = client.get(f"/api/v1/orgs/{org_id}/entitlements")
    assert response.status_code == 200, response.text
    return response.json()


def balances(client, org_id, unit="token"):
    response = client.get(f"/api/v1/orgs/{org_id}/quota/balances?unit={unit}")
    assert response.status_code == 200, response.text
    return response.json()


def test_duplicate_callback_http_is_idempotent_and_grants_once(mt_client):
    login, order, first, headers, body = paid_identity(mt_client)
    assert first.json()["duplicate"] is False
    org_id = login["memberships"][0]["org_id"]
    duplicate = mt_client.post("/api/v1/payments/sandbox/callback", content=body, headers=headers)
    assert duplicate.status_code == 200, duplicate.text
    assert duplicate.json()["duplicate"] is True
    assert duplicate.json()["order"]["status"] == "paid"
    assert len(entitlements(mt_client, org_id)) == 1
    balance = balances(mt_client, org_id)
    assert balance["granted"] == 3_000_000
    assert balance["consumed"] == 0


def test_bad_callback_signature_http_returns_401_without_entitlement(mt_client):
    _, login = register_and_login(mt_client)
    org_id = login["memberships"][0]["org_id"]
    order = create_order(mt_client, org_id, login["csrf_token"], "bad-signature-order")
    headers, body = SandboxProvider("test-sandbox-secret").callback(order, "bad-signature-event", "paid")
    headers["X-Sandbox-Signature"] = "0" * 64
    response = mt_client.post("/api/v1/payments/sandbox/callback", content=body, headers=headers)
    assert response.status_code == 401
    assert response.json() == {"ok": False, "code": "PAYMENT_SIGNATURE_INVALID", "error": "沙箱回调验签失败"}
    assert entitlements(mt_client, org_id) == []
    reread = mt_client.get(f"/api/v1/orgs/{org_id}/orders/{order['id']}")
    assert reread.json()["status"] == "pending"


def test_insufficient_balance_http_returns_409_without_debit(mt_client):
    login, _, _, _, _ = paid_identity(mt_client, "http-quota@example.invalid")
    org_id = login["memberships"][0]["org_id"]
    response = mt_client.post(
        f"/api/v1/orgs/{org_id}/quota/token/consume",
        json={"amount": 3_000_001, "usage_id": "over-balance"},
        headers={"X-CSRF-Token": login["csrf_token"]},
    )
    assert response.status_code == 409
    assert response.json() == {"ok": False, "code": "QUOTA_EXCEEDED", "error": "配额不足，未执行也未扣减"}
    balance = balances(mt_client, org_id)
    assert balance["granted"] == 3_000_000
    assert balance["consumed"] == 0
    assert balance["available"] == 3_000_000
