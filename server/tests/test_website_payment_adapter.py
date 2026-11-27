"""官网收银台支付路由：站点会话 → 多租户真实微信链路（P0/B2）。

过去 ``/api/payments/wechat/orders`` 与 ``/api/payments/wechat/notify`` 是无鉴权
占位接口：先 503、配置齐全后 501，永远不可能成交。现在它们必须：

  · 未登录 401 ``SESSION_REQUIRED``；
  · 已登录但微信参数缺失 503 ``PAYMENT_NOT_CONFIGURED``（不是 501）；
  · 指定非本人组织 403 ``ORG_FORBIDDEN``，且不回落默认组织；
  · notify 是 async 路由，先取原始报文再交验签，非法报文返回 4xx 而不是 501；
  · 参数齐全时真的走 ``PaymentService.create_order`` + ``create_payment``。

外部渠道调用全部注入 transport，不依赖真实商户号与网络。
"""
from __future__ import annotations

import json

from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric import rsa

from app.multitenant import wechat_pay

PASSWORD = "correct horse battery"


def _register(client, email: str = "pay-adapter@example.invalid") -> tuple[str, dict]:
    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    response = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": "Adapter Org",
        "device_name": "pytest", "agreements": agreements,
    })
    assert response.status_code == 201, response.text
    data = response.json()
    return data["memberships"][0]["org_id"], {"X-CSRF-Token": data["csrf_token"]}


def _configure_wechat(monkeypatch, tmp_path):
    merchant = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    merchant_path = tmp_path / "apiclient_key.pem"
    merchant_path.write_bytes(merchant.private_bytes(
        serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8, serialization.NoEncryption(),
    ))
    monkeypatch.setenv("WECHAT_MCHID", "1900000109")
    monkeypatch.setenv("WECHAT_APPID", "wx-adapter-appid")
    monkeypatch.setenv("WECHAT_APIV3_KEY", "0123456789abcdef0123456789abcdef")
    monkeypatch.setenv("WECHAT_CERT_PATH", str(merchant_path))
    monkeypatch.setenv("WECHAT_CERT_SERIAL", "SERIAL123")
    monkeypatch.setenv("WECHAT_NOTIFY_URL", "https://example.invalid/api/payments/wechat/notify")
    monkeypatch.delenv("WECHAT_PLATFORM_CERT_PATH", raising=False)


def _fake_transport(calls: list):
    def transport(method, url, headers, body):
        calls.append({"method": method, "url": url, "headers": headers, "body": body})
        return 200, {}, json.dumps({"code_url": "weixin://wxpay/bizpayurl?pr=adapter"}).encode()
    return transport


def test_orders_requires_site_session(client):
    response = client.post("/api/payments/wechat/orders", json={"plan_code": "cloud_starter"})
    assert response.status_code == 401, response.text
    assert response.json()["code"] == "SESSION_REQUIRED"


def test_orders_defaults_to_own_org_and_fails_closed_without_wechat(client):
    _register(client)
    # 不传 org_id：取当前账号第一个 owner/admin 组织，然后因微信未配置 503。
    response = client.post("/api/payments/wechat/orders", json={"plan_code": "cloud_starter"})
    assert response.status_code == 503, response.text
    assert response.json()["code"] == "PAYMENT_NOT_CONFIGURED"
    assert response.status_code != 501


def test_orders_rejects_org_without_membership(client):
    _register(client)
    response = client.post("/api/payments/wechat/orders", json={
        "plan_code": "cloud_starter", "org_id": "org-not-mine",
    })
    assert response.status_code == 403, response.text
    assert response.json()["code"] == "ORG_FORBIDDEN"


def test_orders_returns_native_payment_when_wechat_configured(client, auth_headers, monkeypatch, tmp_path):
    _configure_wechat(monkeypatch, tmp_path)
    calls: list = []
    monkeypatch.setattr(wechat_pay, "_httpx_transport", _fake_transport(calls))
    priced = client.put("/api/admin/billing/plans/cloud_starter", headers=auth_headers, json={
        "price_minor": 4900, "active": True,
    })
    assert priced.status_code == 200, priced.text
    org_id, _csrf = _register(client, "pay-adapter-happy@example.invalid")

    response = client.post("/api/payments/wechat/orders", json={
        "plan_code": "cloud_starter", "org_id": org_id, "idempotency_key": "web-adapter-1",
    })
    assert response.status_code == 200, response.text
    body = response.json()
    assert body["provider"] == "wechat"
    assert body["order_id"] == body["order"]["id"]
    assert body["currency"] == "CNY"
    assert body["amount_minor"] == 4900 and body["payable_minor"] == 4900
    assert body["code_url"].startswith("weixin://")
    native = [call for call in calls if call["url"].endswith("/v3/pay/transactions/native")]
    assert len(native) == 1
    assert json.loads(native[0]["body"])["out_trade_no"] == body["order_id"]


def test_notify_route_is_real_and_never_501(client, monkeypatch, tmp_path):
    # 未配置：fail-closed 503，绝不是「已实现但 501」。
    unconfigured = client.post("/api/payments/wechat/notify", content=b"{}")
    assert unconfigured.status_code == 503, unconfigured.text
    assert unconfigured.json()["code"] == "PAYMENT_NOT_CONFIGURED"

    # 已配置但没有有效回调信封：验签/解密链路拒绝，返回 4xx 而不是 501。
    _configure_wechat(monkeypatch, tmp_path)
    rejected = client.post("/api/payments/wechat/notify", content=b"{}")
    assert 400 <= rejected.status_code < 500, rejected.text
    assert rejected.status_code != 501
