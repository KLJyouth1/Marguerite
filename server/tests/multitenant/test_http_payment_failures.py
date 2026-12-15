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


def test_alipay_callback_route_exists_and_fails_closed_when_unconfigured(mt_client, monkeypatch):
    """支付宝渠道此前只有 provider、没有回调路由：下单后永远无法落地。

    未配置 ALIPAY_* 时必须 503 PAYMENT_NOT_CONFIGURED（不是 404/500），
    证明路由存在且 fail-closed。
    """
    for key in ("ALIPAY_APPID", "ALIPAY_APP_PRIVATE_KEY_PATH", "ALIPAY_PUBLIC_KEY_PATH", "ALIPAY_NOTIFY_URL"):
        monkeypatch.delenv(key, raising=False)
    response = mt_client.post("/api/v1/payments/alipay/callback", content=b"{}", headers={})
    assert response.status_code == 503, response.text
    assert response.json()["code"] == "PAYMENT_NOT_CONFIGURED"


def test_duplicate_callback_http_is_idempotent_and_grants_once(mt_client):
    login, order, first, headers, body = paid_identity(mt_client)
    assert first.json()["duplicate"] is False
    org_id = login["memberships"][0]["org_id"]
    duplicate = mt_client.post("/api/v1/payments/sandbox/callback", content=body, headers=headers)
    assert duplicate.status_code == 200, duplicate.text
    assert duplicate.json()["duplicate"] is True
    assert duplicate.json()["order"]["status"] == "paid"
    ents = entitlements(mt_client, org_id)
    # 注册试用权益 + 本单权益各一条；重复回调绝不第二次发放本单权益。
    assert len(ents) == 2
    assert sum(item["source_order_id"] == order["id"] for item in ents) == 1
    balance = balances(mt_client, org_id)
    # 注册试用 300_000 + cloud_starter 3_000_000 同账期叠加（bec1cb7f）。
    assert balance["granted"] == 3_300_000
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
    # 只剩注册试用权益；坏签名回调不得产生本单权益。
    assert [item["plan_code"] for item in entitlements(mt_client, org_id)] == ["trial"]
    reread = mt_client.get(f"/api/v1/orgs/{org_id}/orders/{order['id']}")
    assert reread.json()["status"] == "pending"


def test_insufficient_balance_http_returns_409_without_debit(mt_client):
    login, _, _, _, _ = paid_identity(mt_client, "http-quota@example.invalid")
    org_id = login["memberships"][0]["org_id"]
    # 可用额度 = 试用 300_000 + cloud_starter 3_000_000；超支 1 token 也必须整笔拒绝。
    response = mt_client.post(
        f"/api/v1/orgs/{org_id}/quota/token/consume",
        json={"amount": 3_300_001, "usage_id": "over-balance"},
        headers={"X-CSRF-Token": login["csrf_token"]},
    )
    assert response.status_code == 409
    assert response.json() == {"ok": False, "code": "QUOTA_EXCEEDED", "error": "配额不足，未执行也未扣减"}
    balance = balances(mt_client, org_id)
    assert balance["granted"] == 3_300_000
    assert balance["consumed"] == 0
    assert balance["available"] == 3_300_000
