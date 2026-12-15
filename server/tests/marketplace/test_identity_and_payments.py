"""市场 P0：买家身份归属（B3）+ 真实支付（B2）+ 分发开关可写（B4）。

锁死的红线：
1. 带站点会话下单时，请求体买家邮箱必须与登录身份一致（防冒用他人邮箱下单）；
2. 支付与激活都必须能解析出可信身份，且非订单/许可所有人一律 403；
3. 沙箱支付在生产环境仍 fail-closed（503），微信未配置是 503 而不是 501；
4. 微信回调按 (provider,event_id) 幂等、金额/币种/订单号对账，成功后只发一次权益；
5. 分发开关可写且回读真实值，并留审计流水。
"""
from __future__ import annotations

import base64
from contextlib import closing
import json
import sqlite3
import secrets
import time

from cryptography.hazmat.primitives import hashes, serialization
from cryptography.hazmat.primitives.asymmetric import padding, rsa
from cryptography.hazmat.primitives.ciphers.aead import AESGCM

from app.multitenant import wechat_pay

from .test_marketplace import (
    approve_and_publish,
    create_tier,
    prepare_submitted_product,
    register_author,
    sign_all_agreements,
)

ADMIN = {"Authorization": "Bearer test-admin-token"}
PASSWORD = "correct horse battery"
API_V3_KEY = "0123456789abcdef0123456789abcdef"
BUYER_ONE = "buyer-one@example.invalid"
BUYER_TWO = "buyer-two@example.invalid"


def _published_product(client, email: str = "identity@example.invalid") -> tuple[dict, dict]:
    _, headers = register_author(client, email)
    sign_all_agreements(client, headers)
    product = prepare_submitted_product(client, headers)
    tier = create_tier(client, headers, product["id"])
    approve_and_publish(client, ADMIN, product["id"])
    return product, tier


def _order(client, product: dict, tier: dict, buyer: str, key: str) -> dict:
    response = client.post("/api/market/orders", json={
        "product_id": product["id"], "tier_id": tier["id"],
        "buyer_email": buyer, "idempotency_key": key,
    })
    assert response.status_code == 201, response.text
    return response.json()


def _signup_site_user(client, email: str) -> dict:
    """注册站点账号；TestClient 会自动保存会话 Cookie 与 CSRF 头。"""
    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    response = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": "Identity Org",
        "device_name": "pytest", "agreements": agreements,
    })
    assert response.status_code == 201, response.text
    payload = response.json()
    client.headers["X-CSRF-Token"] = payload["csrf_token"]
    return payload


def _mark_email_verified(client, email: str) -> None:
    database = client.app.state.settings.database_url.removeprefix("sqlite:///")
    with sqlite3.connect(database) as connection:
        connection.execute(
            "UPDATE mt_users SET email_verified_at_ms=COALESCE(email_verified_at_ms,1) WHERE email=?",
            (email,),
        )
        connection.commit()


# ---------------------------------------------------------------------------
# 微信回调夹具：真实 RSA 签名 + AES-GCM 加密，只有 transport 是假的
# ---------------------------------------------------------------------------
def _configure_wechat(monkeypatch, tmp_path):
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
    monkeypatch.setenv("WECHAT_MCHID", "1900000109")
    monkeypatch.setenv("WECHAT_APPID", "wx-test-appid")
    monkeypatch.setenv("WECHAT_APIV3_KEY", API_V3_KEY)
    monkeypatch.setenv("WECHAT_CERT_PATH", str(merchant_path))
    monkeypatch.setenv("WECHAT_CERT_SERIAL", "SERIAL123")
    monkeypatch.setenv("WECHAT_NOTIFY_URL", "https://example.invalid/api/market/payments/wechat/notify")
    monkeypatch.setenv("WECHAT_PLATFORM_CERT_PATH", str(platform_path))
    return platform


def _fake_transport(calls: list):
    def transport(method, url, headers, body):
        calls.append({"method": method, "url": url})
        return 200, {}, json.dumps({"code_url": "weixin://wxpay/bizpayurl?pr=market"}).encode()
    return transport


def _callback(platform_key, order_id: str, amount_minor: int, *, event_id: str,
              transaction_id: str = "4200000000200000000009") -> tuple[dict, bytes]:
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


# ---------------------------------------------------------------------------
# B3 归属校验
# ---------------------------------------------------------------------------
def test_create_order_rejects_email_that_differs_from_session(client):
    email = "session-buyer@example.invalid"
    _signup_site_user(client, email)
    _mark_email_verified(client, email)
    product, tier = _published_product(client)

    mismatched = client.post("/api/market/orders", json={
        "product_id": product["id"], "tier_id": tier["id"],
        "buyer_email": "someone-else@example.invalid",
    })
    assert mismatched.status_code == 403
    assert mismatched.json()["code"] == "BUYER_IDENTITY_MISMATCH"

    matched = client.post("/api/market/orders", json={
        "product_id": product["id"], "tier_id": tier["id"],
        "buyer_email": " Session-Buyer@Example.INVALID ",
    })
    assert matched.status_code == 201, matched.text
    order_id = matched.json()["id"]
    with __import__("sqlite3").connect(
        client.app.state.settings.database_url.removeprefix("sqlite:///")
    ) as connection:
        row = connection.execute(
            "SELECT buyer_identity_id FROM market_orders WHERE id=?", (order_id,)
        ).fetchone()
        identity = connection.execute(
            "SELECT email FROM buyer_identity WHERE id=?", (row[0],)
        ).fetchone()
    assert row[0]
    assert identity[0] == "session-buyer@example.invalid"
    assert matched.json()["buyer_token_scope"] == "account"


def test_unverified_session_order_gets_order_scoped_token(client):
    email = "unverified-session@example.invalid"
    _signup_site_user(client, email)
    product, tier = _published_product(client)
    response = client.post("/api/market/orders", json={
        "product_id": product["id"], "tier_id": tier["id"], "buyer_email": email,
    })
    assert response.status_code == 201, response.text
    assert response.json()["buyer_token_scope"] == "order"


def test_anonymous_order_token_cannot_access_other_orders_same_email(client):
    product, tier = _published_product(client)
    first = _order(client, product, tier, BUYER_ONE, "same-email-1")
    second = _order(client, product, tier, BUYER_ONE, "same-email-2")
    first_headers = {"Authorization": f"Bearer {first['buyer_token']}"}

    # 即使 buyer_email 完全相同，匿名订单令牌也不能支付另一张订单。
    cross_pay = client.post(
        f"/api/market/orders/{second['id']}/pay", json={"provider": "sandbox"},
        headers=first_headers,
    )
    assert cross_pay.status_code == 403, cross_pay.text
    assert cross_pay.json()["code"] == "NOT_ORDER_OWNER"

    for order in (first, second):
        paid = client.post(
            f"/api/market/orders/{order['id']}/pay", json={"provider": "sandbox"},
            headers={"Authorization": f"Bearer {order['buyer_token']}"},
        )
        assert paid.status_code == 200, paid.text

    purchases = client.get("/api/market/purchases", headers=first_headers)
    assert purchases.status_code == 200, purchases.text
    assert [item["order"]["id"] for item in purchases.json()["items"]] == [first["id"]]

    detail = client.get(f"/api/market/purchases/{second['id']}", headers=first_headers)
    assert detail.status_code == 404
    assert detail.json()["code"] == "PURCHASE_NOT_FOUND"


def test_verified_cookie_session_can_manage_orders_without_buyer_token(client):
    email = "cookie-buyer@example.invalid"
    session = _signup_site_user(client, email)
    _mark_email_verified(client, email)
    product, tier = _published_product(client)
    order = client.post("/api/market/orders", json={
        "product_id": product["id"], "tier_id": tier["id"], "buyer_email": email,
        "idempotency_key": "cookie-order-1",
    }).json()
    assert order["buyer_token_scope"] == "account"

    # 模拟历史令牌已失效：只保留 Cookie，不带 Authorization。
    client.headers.pop("Authorization", None)
    listing = client.get("/api/market/purchases")
    assert listing.status_code == 200, listing.text
    assert [item["order"]["id"] for item in listing.json()["items"]] == []
    detail = client.get(f"/api/market/purchases/{order['id']}")
    assert detail.status_code == 200, detail.text
    status = client.get(f"/api/market/purchases/status?product_id={product['id']}")
    assert status.status_code == 200, status.text

    paid = client.post(
        f"/api/market/orders/{order['id']}/pay", json={"provider": "sandbox"},
        headers={"X-CSRF-Token": session["csrf_token"]},
    )
    assert paid.status_code == 200, paid.text
    requested = client.post(
        f"/api/market/purchases/{order['id']}/refund-request",
        json={"reason": "Cookie 会话退款测试"},
        headers={"X-CSRF-Token": session["csrf_token"]},
    )
    assert requested.status_code == 202, requested.text

    # Cookie 写操作缺 CSRF 必须仍被拒绝。
    client.headers.pop("X-CSRF-Token", None)
    second = client.post("/api/market/orders", json={
        "product_id": product["id"], "tier_id": tier["id"], "buyer_email": email,
        "idempotency_key": "cookie-order-csrf",
    })
    assert second.status_code == 201, second.text
    missing_csrf = client.post(
        f"/api/market/purchases/{second.json()['id']}/refund-request",
        json={"reason": "缺少 CSRF 的退款请求"},
    )
    assert missing_csrf.status_code == 403
    assert missing_csrf.json()["code"] == "CSRF_REQUIRED"


def test_pay_requires_identity_and_order_owner(client):
    product, tier = _published_product(client)
    order = _order(client, product, tier, BUYER_ONE, "owner-1")
    other = _order(client, product, tier, BUYER_TWO, "owner-2")

    anonymous = client.post(f"/api/market/orders/{order['id']}/pay", json={"provider": "sandbox"})
    assert anonymous.status_code == 401
    assert anonymous.json()["code"] == "BUYER_IDENTITY_REQUIRED"

    stolen = client.post(
        f"/api/market/orders/{order['id']}/pay", json={"provider": "sandbox"},
        headers={"Authorization": f"Bearer {other['buyer_token']}"},
    )
    assert stolen.status_code == 403
    assert stolen.json()["code"] == "NOT_ORDER_OWNER"

    owned = client.post(
        f"/api/market/orders/{order['id']}/pay", json={"provider": "sandbox"},
        headers={"Authorization": f"Bearer {order['buyer_token']}"},
    )
    assert owned.status_code == 200, owned.text
    assert owned.json()["license"]["status"] == "active"


def test_activate_license_rejects_non_owner(client):
    product, tier = _published_product(client)
    order = _order(client, product, tier, BUYER_ONE, "activate-1")
    paid = client.post(
        f"/api/market/orders/{order['id']}/pay", json={"provider": "sandbox"},
        headers={"Authorization": f"Bearer {order['buyer_token']}"},
    ).json()
    license_id = paid["license"]["id"]
    other = _order(client, product, tier, BUYER_TWO, "activate-2")

    stolen = client.post(
        f"/api/market/licenses/{license_id}/activate",
        json={"buyer_email": BUYER_ONE, "device_fingerprint": "device-thief-0001"},
        headers={"Authorization": f"Bearer {other['buyer_token']}"},
    )
    assert stolen.status_code == 403
    assert stolen.json()["code"] == "NOT_LICENSE_OWNER"

    owned = client.post(
        f"/api/market/licenses/{license_id}/activate",
        json={"buyer_email": BUYER_ONE, "device_fingerprint": "device-owner-0001"},
        headers={"Authorization": f"Bearer {order['buyer_token']}"},
    )
    assert owned.status_code == 200, owned.text
    assert owned.json()["license_token"]


def test_activate_blocks_declared_outdated_client_but_allows_unknown_version(client):
    """版本门禁的边界：声明了旧版本必须 426，未声明版本不阻断首激活。

    种子运营策略把 hard_floor 设成 0.9.0（见 db/seed.sql），update_verdict 会把
    空版本折算成 0.0.0；若不对「未声明」单独处理，所有不带 client_version 的
    合法客户端（新装 CLI、curl、首激活）都会被判过期而拿不到已购买的许可。
    """
    product, tier = _published_product(client)
    order = _order(client, product, tier, BUYER_ONE, "activate-version-1")
    paid = client.post(
        f"/api/market/orders/{order['id']}/pay", json={"provider": "sandbox"},
        headers={"Authorization": f"Bearer {order['buyer_token']}"},
    ).json()
    license_id = paid["license"]["id"]
    headers = {"Authorization": f"Bearer {order['buyer_token']}"}

    outdated = client.post(
        f"/api/market/licenses/{license_id}/activate",
        json={"buyer_email": BUYER_ONE, "device_fingerprint": "device-old-0001",
              "client_version": "0.0.1"},
        headers=headers,
    )
    assert outdated.status_code == 426, outdated.text
    assert outdated.json()["code"] == "MARKET_UPDATE_REQUIRED"

    unknown = client.post(
        f"/api/market/licenses/{license_id}/activate",
        json={"buyer_email": BUYER_ONE, "device_fingerprint": "device-unknown-0001"},
        headers=headers,
    )
    assert unknown.status_code == 200, unknown.text


def test_legacy_unscoped_buyer_tokens_are_revoked_once_on_migration(client):
    database = client.app.state.settings.database_url.removeprefix("sqlite:///")
    with __import__("sqlite3").connect(database) as connection:
        # 模拟旧库：先移除新列，再放回一个历史邮箱级令牌。
        connection.execute("ALTER TABLE market_buyer_tokens DROP COLUMN order_id")
        connection.execute(
            "INSERT INTO market_buyer_tokens(id,buyer_email,token_hash,created_at) "
            "VALUES('mkt_btok_legacy',?,?,'2026-12-01T00:00:00+08:00')",
            (BUYER_ONE, "legacy-token-hash"),
        )
        connection.commit()

    from app.marketplace.db import migrate_marketplace
    from app.db import connect

    with closing(connect(client.app.state.settings.database_url)) as connection:
        migrate_marketplace(connection)
        first_revoked = connection.execute(
            "SELECT revoked_at FROM market_buyer_tokens WHERE id='mkt_btok_legacy'"
        ).fetchone()[0]
        assert first_revoked
        connection.execute(
            "INSERT INTO market_buyer_tokens(id,buyer_email,token_hash,created_at,order_id) "
            "VALUES('mkt_btok_new_account',?,'new-account-hash','2026-12-06T00:00:00+08:00','')",
            (BUYER_ONE,),
        )
        connection.commit()
        migrate_marketplace(connection)
        new_revoked = connection.execute(
            "SELECT revoked_at FROM market_buyer_tokens WHERE id='mkt_btok_new_account'"
        ).fetchone()[0]
        assert new_revoked is None


# ---------------------------------------------------------------------------
# B2 真实支付
# ---------------------------------------------------------------------------
def test_sandbox_payment_still_fails_closed_in_production(client, monkeypatch):
    product, tier = _published_product(client)
    order = _order(client, product, tier, BUYER_ONE, "prod-sandbox")
    monkeypatch.setenv("MARGUERITE_ENV", "production")

    response = client.post(
        f"/api/market/orders/{order['id']}/pay", json={"provider": "sandbox"},
        headers={"Authorization": f"Bearer {order['buyer_token']}"},
    )
    assert response.status_code == 503
    assert response.json()["code"] == "PAYMENT_NOT_CONFIGURED"


def test_wechat_unconfigured_is_503_not_501(client):
    product, tier = _published_product(client)
    order = _order(client, product, tier, BUYER_ONE, "wechat-unconfigured")

    response = client.post(
        f"/api/market/orders/{order['id']}/pay", json={"provider": "wechat"},
        headers={"Authorization": f"Bearer {order['buyer_token']}"},
    )
    assert response.status_code == 503
    assert response.json()["code"] == "PAYMENT_NOT_CONFIGURED"


def test_wechat_native_payment_then_callback_grants_once(client, monkeypatch, tmp_path):
    platform = _configure_wechat(monkeypatch, tmp_path)
    calls: list = []
    monkeypatch.setattr(wechat_pay, "_httpx_transport", _fake_transport(calls))

    product, tier = _published_product(client)
    order = _order(client, product, tier, BUYER_ONE, "wechat-1")

    pay = client.post(
        f"/api/market/orders/{order['id']}/pay", json={"provider": "wechat"},
        headers={"Authorization": f"Bearer {order['buyer_token']}"},
    )
    assert pay.status_code == 200, pay.text
    paid_body = pay.json()
    assert paid_body["payment"]["provider"] == "wechat"
    assert paid_body["payment"]["code_url"].startswith("weixin://")
    assert paid_body["channel"]["mode"] == "wechat"
    assert paid_body["license"]["id"] is None
    assert calls and calls[0]["url"].endswith("/v3/pay/transactions/native")

    headers, body = _callback(platform, order["id"], tier["price_cents"], event_id="evt-market-1")
    first = client.post("/api/market/payments/wechat/notify", content=body, headers=headers)
    assert first.status_code == 200, first.text
    assert first.json() == {"code": "SUCCESS", "message": "成功"}

    db_path = client.app.state.settings.database_url.removeprefix("sqlite:///")
    with __import__("sqlite3").connect(db_path) as connection:
        status = connection.execute(
            "SELECT status, provider, provider_order_id FROM market_orders WHERE id=?", (order["id"],)
        ).fetchone()
        licenses = connection.execute(
            "SELECT COUNT(*) FROM market_licenses WHERE order_id=?", (order["id"],)
        ).fetchone()[0]
        ledger = connection.execute(
            "SELECT COUNT(*) FROM market_ledger_entries WHERE order_id=? AND entry_type='sale'",
            (order["id"],),
        ).fetchone()[0]
    assert status[0] == "paid"
    assert status[1] == "wechat"
    assert status[2] == "4200000000200000000009"
    assert licenses == 1
    assert ledger == 1

    # 同一事件重放：幂等成功，不再发权益。
    replay = client.post("/api/market/payments/wechat/notify", content=body, headers=headers)
    assert replay.status_code == 200, replay.text
    # 同事件 ID 但内容不同：409。
    conflict_headers, conflict_body = _callback(
        platform, order["id"], tier["price_cents"], event_id="evt-market-1",
        transaction_id="4200000000200000000010",
    )
    conflict = client.post("/api/market/payments/wechat/notify", content=conflict_body, headers=conflict_headers)
    assert conflict.status_code == 409
    assert conflict.json()["code"] == "PAYMENT_EVENT_CONFLICT"
    # 新事件但金额被篡改：409。
    bad_headers, bad_body = _callback(platform, order["id"], 1, event_id="evt-market-2")
    bad = client.post("/api/market/payments/wechat/notify", content=bad_body, headers=bad_headers)
    assert bad.status_code == 409
    assert bad.json()["code"] == "PAYMENT_AMOUNT_MISMATCH"
    # 新事件、内容一致：仍只发一次（订单已 paid，回放）。
    extra_headers, extra_body = _callback(platform, order["id"], tier["price_cents"], event_id="evt-market-3")
    extra = client.post("/api/market/payments/wechat/notify", content=extra_body, headers=extra_headers)
    assert extra.status_code == 200, extra.text
    with __import__("sqlite3").connect(db_path) as connection:
        assert connection.execute(
            "SELECT COUNT(*) FROM market_licenses WHERE order_id=?", (order["id"],)
        ).fetchone()[0] == 1


# ---------------------------------------------------------------------------
# B4 分发开关可写
# ---------------------------------------------------------------------------
def test_distribution_switch_is_writable_and_read_back(client):
    default = client.get("/api/market/admin/summary", headers=ADMIN).json()
    assert default["distribution_enabled"] is False

    enabled = client.put("/api/market/admin/distribution", headers=ADMIN, json={"enabled": True})
    assert enabled.status_code == 200, enabled.text
    body = enabled.json()
    assert body["distribution_enabled"] is True
    assert body["previous"] is False
    assert body["readback"] is True

    summary = client.get("/api/market/admin/summary", headers=ADMIN).json()
    assert summary["distribution_enabled"] is True

    disabled = client.put("/api/market/admin/distribution", headers=ADMIN, json={"enabled": False})
    assert disabled.status_code == 200, disabled.text
    assert disabled.json()["distribution_enabled"] is False
    assert client.get("/api/market/admin/summary", headers=ADMIN).json()["distribution_enabled"] is False

    with __import__("sqlite3").connect(
        client.app.state.settings.database_url.removeprefix("sqlite:///")
    ) as connection:
        events = connection.execute(
            "SELECT old_value, new_value FROM market_settings_events "
            "WHERE setting='distribution_enabled' ORDER BY id"
        ).fetchall()
    assert [tuple(row) for row in events] == [("0", "1"), ("1", "0")]


def test_distribution_switch_requires_admin_role(client):
    response = client.put("/api/market/admin/distribution", json={"enabled": True})
    assert response.status_code == 401
