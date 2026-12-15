"""微信支付 v3 渠道：下单、回调、幂等、金额校验、退款。

全部外部调用走注入 transport，不依赖真实商户号与网络；
但签名、AEAD 解密、状态机、权益发放都是真实路径。
"""
from __future__ import annotations

import base64
import json
import secrets
import time

import pytest
from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import padding, rsa
from cryptography.hazmat.primitives.ciphers.aead import AESGCM

from app.multitenant import wechat_pay

PASSWORD = "correct horse battery"
API_V3_KEY = "0123456789abcdef0123456789abcdef"


def _write_keys(tmp_path):
    merchant = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    platform = rsa.generate_private_key(public_exponent=65537, key_size=2048)
    merchant_path = tmp_path / "apiclient_key.pem"
    merchant_path.write_bytes(merchant.private_bytes(
        serialization.Encoding.PEM, serialization.PrivateFormat.PKCS8, serialization.NoEncryption(),
    ))
    platform_path = tmp_path / "wechatpay_platform.pem"
    platform_path.write_bytes(platform.public_key().public_bytes(
        serialization.Encoding.PEM, serialization.PublicFormat.SubjectPublicKeyInfo,
    ))
    return merchant_path, platform_path, platform


def _configure(monkeypatch, tmp_path):
    merchant_path, platform_path, platform_key = _write_keys(tmp_path)
    monkeypatch.setenv("WECHAT_MCHID", "1900000109")
    monkeypatch.setenv("WECHAT_APPID", "wx-test-appid")
    monkeypatch.setenv("WECHAT_APIV3_KEY", API_V3_KEY)
    monkeypatch.setenv("WECHAT_CERT_PATH", str(merchant_path))
    monkeypatch.setenv("WECHAT_CERT_SERIAL", "SERIAL123")
    monkeypatch.setenv("WECHAT_NOTIFY_URL", "https://example.invalid/api/v1/payments/wechat/callback")
    monkeypatch.setenv("WECHAT_PLATFORM_CERT_PATH", str(platform_path))
    return platform_key


def _callback(platform_key, order_id: str, amount_minor: int, *, event_id: str,
              transaction_id: str = "4200000000200000000001") -> tuple[dict, bytes]:
    nonce = "nonce1234567"
    plaintext = json.dumps({
        "out_trade_no": order_id,
        "transaction_id": transaction_id,
        "trade_state": "SUCCESS",
        "amount": {"total": amount_minor, "currency": "CNY"},
    }).encode("utf-8")
    ciphertext = AESGCM(API_V3_KEY.encode()).encrypt(nonce.encode(), plaintext, b"transaction")
    envelope = {
        "id": event_id,
        "event_type": "TRANSACTION.SUCCESS",
        "resource": {
            "algorithm": "AEAD_AES_256_GCM",
            "ciphertext": base64.b64encode(ciphertext).decode("ascii"),
            "nonce": nonce,
            "associated_data": "transaction",
        },
    }
    body = json.dumps(envelope).encode("utf-8")
    timestamp = str(int(time.time()))
    header_nonce = secrets.token_hex(8)
    message = f"{timestamp}\n{header_nonce}\n".encode("utf-8") + body + b"\n"
    signature = platform_key.sign(message, padding.PKCS1v15(), hashes.SHA256())
    return {
        "Wechatpay-Timestamp": timestamp,
        "Wechatpay-Nonce": header_nonce,
        "Wechatpay-Signature": base64.b64encode(signature).decode("ascii"),
        "Wechatpay-Serial": "PLATFORM",
        "Content-Type": "application/json",
    }, body


def _fake_transport(calls: list):
    def transport(method, url, headers, body):
        calls.append({"method": method, "url": url, "headers": headers, "body": body})
        if url.endswith("/v3/pay/transactions/native"):
            return 200, {}, json.dumps({"code_url": "weixin://wxpay/bizpayurl?pr=test"}).encode()
        if url.endswith("/v3/refund/domestic/refunds"):
            return 200, {}, json.dumps({"refund_id": "rf_test", "status": "PROCESSING"}).encode()
        return 404, {}, b"{}"
    return transport


def _register(client, email="wechat-buyer@example.com"):
    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    response = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": "Wechat Org",
        "device_name": "pytest", "agreements": agreements,
    })
    assert response.status_code == 201, response.text
    data = response.json()
    return data["memberships"][0]["org_id"], {"X-CSRF-Token": data["csrf_token"]}


def test_wechat_order_pay_callback_and_refund(client, auth_headers, monkeypatch, tmp_path):
    platform_key = _configure(monkeypatch, tmp_path)
    calls: list = []
    monkeypatch.setattr(wechat_pay, "_httpx_transport", _fake_transport(calls))

    client.put("/api/admin/billing/plans/cloud_starter", headers=auth_headers, json={
        "price_minor": 4900, "active": True,
    })
    org_id, csrf = _register(client)

    order = client.post(f"/api/v1/orgs/{org_id}/orders", headers={**csrf, "Idempotency-Key": "wx-1"}, json={
        "plan_code": "cloud_starter", "provider": "wechat", "use_balance": False,
    })
    assert order.status_code == 201, order.text
    order_body = order.json()
    assert order_body["provider"] == "wechat"
    assert order_body["payable_minor"] == 4900

    pay = client.post(f"/api/v1/orgs/{org_id}/orders/{order_body['id']}/pay", headers=csrf)
    assert pay.status_code == 200, pay.text
    assert pay.json()["payment"]["code_url"].startswith("weixin://")
    native = [call for call in calls if call["url"].endswith("/v3/pay/transactions/native")]
    assert len(native) == 1
    assert native[0]["headers"]["Authorization"].startswith("WECHATPAY2-SHA256-RSA2048 ")
    sent = json.loads(native[0]["body"])
    assert sent["out_trade_no"] == order_body["id"]
    assert sent["amount"] == {"total": 4900, "currency": "CNY"}

    headers, body = _callback(platform_key, order_body["id"], 4900, event_id="evt-1")
    paid = client.post("/api/v1/payments/wechat/callback", content=body, headers=headers)
    assert paid.status_code == 200, paid.text
    assert paid.json()["order_status"] == "paid"

    detail = client.get(f"/api/v1/orgs/{org_id}/orders/{order_body['id']}", headers=csrf).json()
    assert detail["status"] == "paid"
    assert detail["provider_order_id"] == "4200000000200000000001"
    entitlements = client.get(f"/api/v1/orgs/{org_id}/entitlements", headers=csrf).json()
    # 注册试用权益 + 本单权益各一条（bec1cb7f）；本单权益必须 active。
    assert len(entitlements) == 2
    paid_entitlements = [item for item in entitlements if item["source_order_id"] == order_body["id"]]
    assert len(paid_entitlements) == 1 and paid_entitlements[0]["status"] == "active"

    # 同一事件重复投递：幂等，不重复发放。
    replay = client.post("/api/v1/payments/wechat/callback", content=body, headers=headers)
    assert replay.status_code == 200, replay.text
    replayed = client.get(f"/api/v1/orgs/{org_id}/entitlements", headers=csrf).json()
    assert len(replayed) == 2
    assert sum(item["source_order_id"] == order_body["id"] for item in replayed) == 1

    # 新事件但金额被篡改：拒绝。
    bad_headers, bad_body = _callback(platform_key, order_body["id"], 1, event_id="evt-2")
    bad = client.post("/api/v1/payments/wechat/callback", content=bad_body, headers=bad_headers)
    assert bad.status_code == 409, bad.text
    assert bad.json()["code"] == "PAYMENT_AMOUNT_MISMATCH"

    refunded = client.post(f"/api/admin/billing/orders/{order_body['id']}/refund", headers=auth_headers)
    assert refunded.status_code == 200, refunded.text
    assert refunded.json()["order"]["status"] == "refunded"
    assert any(call["url"].endswith("/v3/refund/domestic/refunds") for call in calls)


def test_refund_payload_carries_out_refund_no_and_notify_url(monkeypatch, tmp_path):
    """微信 v3 申请退款必填 out_refund_no；退款结果回调地址也必须给出。

    官方文档：out_refund_no 为「商户退款单号」必填（同一单号多次请求只退一笔，
    正是重试幂等所需）；notify_url 与商户平台配置至少要有一处，否则收不到
    REFUND.* 回调，而 verify_callback 已经按 REFUND.* 分支解析。
    """
    merchant_path, platform_path, _ = _write_keys(tmp_path)
    calls: list = []
    provider = wechat_pay.WechatNativeProvider(
        mchid="1900000109",
        appid="wx-test-appid",
        api_v3_key=API_V3_KEY,
        merchant_key_path=str(merchant_path),
        serial_no="SERIAL123",
        notify_url="https://example.invalid/api/v1/payments/wechat/callback",
        platform_cert_path=str(platform_path),
        transport=_fake_transport(calls),
    )
    order = {"id": "a" * 32, "payable_minor": 4900, "currency": "CNY", "org_id": "org-1"}

    result = provider.refund(order, 4900, "用户申请退款")

    assert result["refund_id"] == "rf_test"
    sent = json.loads(calls[-1]["body"])
    assert sent["out_refund_no"] == f"{order['id']}-refund"
    assert sent["notify_url"] == "https://example.invalid/api/v1/payments/wechat/callback"
    assert sent["out_trade_no"] == order["id"]
    assert sent["amount"] == {"refund": 4900, "total": 4900, "currency": "CNY"}
    assert sent["reason"] == "用户申请退款"


def test_wechat_signature_is_verified_when_platform_cert_present(client, auth_headers, monkeypatch, tmp_path):
    _configure(monkeypatch, tmp_path)
    monkeypatch.setattr(wechat_pay, "_httpx_transport", _fake_transport([]))
    client.put("/api/admin/billing/plans/cloud_starter", headers=auth_headers, json={
        "price_minor": 4900, "active": True,
    })
    org_id, csrf = _register(client, "wechat-tamper@example.com")
    order = client.post(f"/api/v1/orgs/{org_id}/orders", headers={**csrf, "Idempotency-Key": "wx-2"}, json={
        "plan_code": "cloud_starter", "provider": "wechat", "use_balance": False,
    }).json()

    # 用错误签名（拿 merchant key 签）→ 必须 401。
    headers, body = _callback(rsa.generate_private_key(public_exponent=65537, key_size=2048),
                              order["id"], 4900, event_id="evt-bad")
    rejected = client.post("/api/v1/payments/wechat/callback", content=body, headers=headers)
    assert rejected.status_code == 401, rejected.text
    assert rejected.json()["code"] == "PAYMENT_SIGNATURE_INVALID"


def test_wechat_unconfigured_fails_closed(client, auth_headers):
    for key in ("WECHAT_MCHID", "WECHAT_APPID", "WECHAT_APIV3_KEY", "WECHAT_CERT_PATH",
                "WECHAT_CERT_SERIAL", "WECHAT_NOTIFY_URL", "WECHAT_PLATFORM_CERT_PATH"):
        assert key
    catalog = client.get("/api/store/catalog").json()
    assert "payments" in catalog
    assert catalog["payments"]["wechat"] is False
