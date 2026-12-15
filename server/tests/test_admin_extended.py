from __future__ import annotations

import json
import os
import sqlite3

from fastapi.testclient import TestClient

from app.email_templates import render_email, render_link_email
from app.auth import hash_password
from tests.test_api import bundle_bytes, metadata, upload


def verify_mfa(client: TestClient, pending: dict) -> dict:
    verified = client.post(
        "/api/admin/login/key",
        json={"key": client.app.state.test_admin_key},
        headers={"X-Admin-CSRF": pending["csrf_token"]},
    )
    assert verified.status_code == 200, verified.text
    return verified.json()


def login(client: TestClient) -> str:
    response = client.post("/api/admin/login", json={"password": "test-password"})
    assert response.status_code == 200, response.text
    return verify_mfa(client, response.json())["csrf_token"]


def test_session_cookie_login_and_csrf(client: TestClient):
    assert client.post("/api/admin/login", json={"password": "wrong"}).status_code == 401
    csrf = login(client)
    assert "marguerite_admin_session" in client.cookies
    assert client.get("/api/admin/session").status_code == 200
    assert client.post("/api/admin/campaigns", json={}).status_code == 403
    assert client.get("/api/admin/audit").status_code == 200
    assert client.post("/api/admin/logout", headers={"X-Admin-CSRF": csrf}).status_code == 200
    assert client.get("/api/admin/session").status_code == 401
    database = client.app.state.settings.database_url.removeprefix("sqlite:///")
    with sqlite3.connect(database) as connection:
        row = connection.execute("SELECT admin_user_id, created_at, expires_at, revoked_at, ip, user_agent FROM admin_sessions").fetchone()
    assert row[0] == "owner"
    assert all(row[index] for index in (1, 2, 3, 4, 5))


def test_campaign_full_crud_and_writable_json(client: TestClient, auth_headers, tmp_path):
    payload = {
        "id": "campaign-crud",
        "title": "CRUD 活动",
        "start": "2026-11-01T00:00:00+08:00",
        "end": "2026-12-01T00:00:00+08:00",
        "visible_pages": ["/index.html", "/index.en.html"],
        "scope": "individual",
        "note": "测试用",
    }
    assert client.post("/api/admin/campaigns", headers=auth_headers, json=payload).status_code == 201
    exported = tmp_path / "data" / "campaigns.json"
    assert exported.is_file()
    assert any(item["id"] == "campaign-crud" for item in json.loads(exported.read_text(encoding="utf-8")))
    english = client.get("/api/campaigns", params={"at": "2026-11-15T00:00:00+08:00", "page": "/index.en.html", "scope": "individual"})
    assert any(item["id"] == "campaign-crud" for item in english.json())

    updated = dict(payload, title="已更新", visible_pages=["/index.html"])
    assert client.put("/api/admin/campaigns/campaign-crud", headers=auth_headers, json=updated).status_code == 200
    assert client.delete("/api/admin/campaigns/campaign-crud", headers=auth_headers).status_code == 200
    assert all(item["id"] != "campaign-crud" for item in json.loads(exported.read_text(encoding="utf-8")))


def test_license_tier_edit_and_json_export(client: TestClient, auth_headers, tmp_path):
    response = client.put("/api/admin/license-tiers/personal_commercial", headers=auth_headers, json={
        "name": "个人 Pro 展示",
        "price": 49,
        "currency": "CNY",
        "scope": "individual",
        "features": ["展示 A", "展示 B"],
        "note": "首版定价，可在后台调整",
    })
    assert response.status_code == 200
    tiers = client.get("/api/license-tiers").json()
    assert next(item for item in tiers if item["id"] == "personal_commercial")["price"] == 49
    exported = json.loads((tmp_path / "data" / "license-tiers.json").read_text(encoding="utf-8"))
    assert next(item for item in exported if item["id"] == "personal_commercial")["name"] == "个人 Pro 展示"


def test_license_tier_feature_keys_are_writable_and_validated(client: TestClient, auth_headers):
    """后台改档必须能改「门禁键」，否则只是改文案、不改行为。"""
    base = {
        "name": "个人商用",
        "price": 39,
        "currency": "CNY",
        "scope": "individual",
        "features": ["展示 A"],
        "note": "首版定价，可在后台调整",
    }
    # 1) 不传 feature_keys：保持原值（老表单/老客户端兼容）
    assert client.put("/api/admin/license-tiers/personal_commercial", headers=auth_headers, json=base).status_code == 200
    row = next(item for item in client.get("/api/license-tiers").json() if item["id"] == "personal_commercial")
    assert "market.private.read" in row["feature_keys"]

    # 2) 传 feature_keys：真的写进 license_tiers.feature_keys_json
    response = client.put(
        "/api/admin/license-tiers/personal_commercial",
        headers=auth_headers,
        json=dict(base, feature_keys=["workbench.chat", "market.private.read"]),
    )
    assert response.status_code == 200, response.text
    assert response.json()["feature_keys"] == ["workbench.chat", "market.private.read"]

    # 3) 未知键必须 422，并且不落库
    response = client.put(
        "/api/admin/license-tiers/personal_commercial",
        headers=auth_headers,
        json=dict(base, feature_keys=["workbench.chat", "market.private.read", "market.typo"]),
    )
    assert response.status_code == 422
    assert response.json()["code"] == "FEATURE_KEY_UNKNOWN"
    row = next(item for item in client.get("/api/license-tiers").json() if item["id"] == "personal_commercial")
    assert row["feature_keys"] == ["workbench.chat", "market.private.read"]


def test_tier_ladder_rejects_downgrade(client: TestClient, auth_headers):
    """高档不能缺低档的权益：写坏阶梯必须 409 并指出具体键。"""
    base = {
        "name": "专业", "price": 59, "currency": "CNY", "scope": "individual",
        "features": ["展示 A"], "note": "首版定价，可在后台调整",
    }
    # Pro 去掉 Creator 的 workbench.chat → Creator 有而 Pro 没有。
    response = client.put(
        "/api/admin/license-tiers/professional",
        headers=auth_headers,
        json=dict(base, feature_keys=["market.private.read"]),
    )
    assert response.status_code == 409, response.text
    assert response.json()["code"] == "TIER_LADDER_INVALID"
    assert "workbench.chat" in response.json()["error"]
    # 回滚：没有落库。
    row = next(item for item in client.get("/api/license-tiers").json() if item["id"] == "professional")
    assert "workbench.chat" in row["feature_keys"]


def test_asset_review_queue_controls_public_visibility(client: TestClient, auth_headers):
    created = upload(client, asset_id="review-test")
    assert created.status_code == 201
    assert created.json()["status"] == "pending"
    assert client.get("/api/assets").json() == []
    queue = client.get("/api/admin/assets", headers=auth_headers).json()
    assert queue[0]["status"] == "pending"
    assert client.post("/api/admin/assets/review-test/review", headers=auth_headers, json={"status": "approved", "note": "已校验"}).status_code == 200
    assert [item["id"] for item in client.get("/api/assets").json()] == ["review-test"]
    assert client.post("/api/admin/assets/review-test/review", headers=auth_headers, json={"status": "rejected", "note": "下架"}).status_code == 200
    assert client.get("/api/assets").json() == []


def test_payment_config_masks_secret_and_endpoint_requires_session(client: TestClient, auth_headers):
    # 收银台下单接口自 2026-11 起是真实链路（站点会话 → 多租户微信 Native），
    # 未登录必须是 401 而不是「先 503 再 501」的占位语义；该契约由
    # tests/test_website_payment_adapter.py 逐条覆盖，这里只锁两点：
    # 未登录不泄露任何支付配置状态，且后台配置面把密钥脱敏。
    anonymous = client.post("/api/payments/wechat/orders", json={"plan_code": "cloud_starter"})
    assert anonymous.status_code == 401
    assert anonymous.json()["code"] == "SESSION_REQUIRED"
    assert "mchid" not in json.dumps(anonymous.json())

    # 夹具必须满足 put_payment 的保存前校验（_validate_payment_save）：
    # mchid 纯数字、appid 为 wx + 16 位十六进制、api_v3_key 恰 32 字节、
    # 证书路径指向真实存在的文件、notify_url 必须 https。
    # 证书用测试文件自身充当（os.path.isfile 必为真），不引入额外夹具。
    configured = client.put("/api/admin/payment", headers=auth_headers, json={
        "mchid": "1234567890",
        "appid": "wx0123456789abcdef",
        "api_v3_key": "0123456789abcdef0123456789abcdef",
        "cert_path": __file__,
        "platform_cert_path": __file__,
        "cert_serial": "example-serial",
        "notify_url": "https://example.invalid/api/payments/wechat/notify",
    })
    assert configured.status_code == 200
    visible = client.get("/api/admin/payment", headers=auth_headers).json()
    assert visible["api_v3_key_configured"] is True
    assert "0123456789abcdef0123456789abcdef" not in json.dumps(visible)


def test_email_templates_render_branded_html_and_escape_values():
    rendered = render_email("review_notification", "user@example.invalid", {
        "status": "<b>通过</b>", "note": "请勿转发 & 保留证据",
    })
    assert "<b>通过</b>" not in rendered["html"]
    assert "&lt;b&gt;通过&lt;/b&gt;" in rendered["html"]
    assert "&amp;" in rendered["html"]
    assert "Marguerite" in rendered["html"]
    assert rendered["body"].startswith("你的申请审核结果")

    link = render_link_email(
        purpose="reset", recipient="user@example.invalid",
        url="https://example.invalid/reset?token=a&next=/account", expires_minutes=30,
    )
    assert "https://example.invalid/reset?token=a&amp;next=/account" in link["html"]
    assert "https://example.invalid/reset?token=a&next=/account" in link["body"]
    assert "30 分钟" in link["html"]


def test_smtp_unconfigured_logs_failures_and_templates(client: TestClient, auth_headers):
    for kind in ("registration_verification", "review_notification", "invite", "marketing"):
        response = client.post("/api/admin/email/send", headers=auth_headers, json={"type": kind, "recipient": "user@example.invalid"})
        assert response.status_code == 503
        assert response.json()["code"] == "SMTP_NOT_CONFIGURED"
    logs = client.get("/api/admin/email/logs", headers=auth_headers).json()
    assert len(logs) == 4
    assert all(item["result"] == "failed" and item["failure_reason"] == "SMTP_NOT_CONFIGURED" for item in logs)
    assert all(item["template"] and item["retry_count"] == 0 and item["provider_message_id"] is None for item in logs)
    rendered = render_email("marketing", "user@example.invalid", {"unsubscribe_url": "https://example.invalid/unsubscribe?token=x"})
    assert "https://example.invalid/unsubscribe?token=x" in rendered["body"]

    saved = client.put("/api/admin/smtp", headers=auth_headers, json={
        "host": "smtp.example.invalid", "port": 587, "tls": True,
        "username": "bot@example.invalid", "password": "test-only-password",
        "from_address": "bot@example.invalid", "reply_to": "reply@example.invalid",
    })
    assert saved.status_code == 200
    visible = client.get("/api/admin/smtp", headers=auth_headers).json()
    assert visible["password_configured"] is True
    assert "test-only-password" not in json.dumps(visible)


def test_application_invite_trial_state_machine_and_abuse_limit(client: TestClient, auth_headers):
    created = client.post("/api/applications", json={"email": "trial@example.invalid", "reason": "试用"})
    assert created.status_code == 201
    application_id = created.json()["id"]
    reviewed = client.post(f"/api/admin/applications/{application_id}/review", headers=auth_headers, json={"status": "approved", "note": "通过", "tier_id": "personal_commercial"})
    assert reviewed.status_code == 200
    assert reviewed.json()["tier_id"] == "personal_commercial"
    invite = reviewed.json()["invite_code"]
    invites = client.get("/api/admin/invites", headers=auth_headers).json()
    assert next(item for item in invites if item["code"] == invite)["tier_id"] == "personal_commercial"
    assert reviewed.json()["expires_at"].endswith("+08:00")
    redeemed = client.post("/api/trials/redeem", json={"code": invite, "email": "trial@example.invalid"})
    assert redeemed.status_code == 201
    assert redeemed.json()["status"] == "active"
    assert client.post("/api/trials/redeem", json={"code": invite, "email": "trial@example.invalid"}).status_code == 409

    second = client.post("/api/applications", json={"email": "trial@example.invalid", "reason": "第二次"})
    assert second.status_code == 201
    third = client.post("/api/applications", json={"email": "trial@example.invalid", "reason": "第三次"})
    assert third.status_code == 201
    fourth = client.post("/api/applications", json={"email": "trial@example.invalid", "reason": "超限"})
    assert fourth.status_code == 429
    assert fourth.json()["code"] == "APPLICATION_RATE_LIMITED"


def test_invite_can_be_revoked(client: TestClient, auth_headers):
    application = client.post("/api/applications", json={"email": "revoke@example.invalid", "reason": "试用"}).json()
    reviewed = client.post(f"/api/admin/applications/{application['id']}/review", headers=auth_headers, json={"status": "approved", "note": "通过"}).json()
    assert client.post(f"/api/admin/invites/{reviewed['invite_code']}/revoke", headers=auth_headers).status_code == 200
    response = client.post("/api/trials/redeem", json={"code": reviewed["invite_code"], "email": "revoke@example.invalid"})
    assert response.status_code == 409
    assert response.json()["code"] == "INVITE_REVOKED"


def test_payment_config_requires_owner_csrf_and_writes_audit(client: TestClient, auth_headers):
    csrf = login(client)
    payload = {"updates": {"HYPERSWITCH_KEY": "hs-test-secret-0001"}}
    # cookie 会话写操作缺 CSRF 必须 403，且不得写 .env
    missing = client.post("/api/admin/payment-config", json=payload)
    assert missing.status_code == 403, missing.text
    assert not os.path.exists(os.environ["SITE_ENV_FILE"]) or "HYPERSWITCH_KEY" not in open(
        os.environ["SITE_ENV_FILE"], encoding="utf-8"
    ).read()
    try:
        saved = client.post(
            "/api/admin/payment-config",
            headers={"X-Admin-CSRF": csrf},
            json=payload,
        )
        assert saved.status_code == 200, saved.text
        assert saved.json()["updated_keys"] == ["HYPERSWITCH_KEY"]
        assert "HYPERSWITCH_KEY=hs-test-secret-0001" in open(
            os.environ["SITE_ENV_FILE"], encoding="utf-8"
        ).read()
        audit = client.get("/api/admin/audit", headers=auth_headers).json()
        assert any(
            item["action"] == "payment_config.update" and item["target"] == "payment-config"
            for item in audit
        )
        # 状态读取只回脱敏值，绝不回传明文。
        status = client.get("/api/admin/payment-config", headers=auth_headers)
        assert status.status_code == 200
        assert "hs-test-secret-0001" not in status.text
    finally:
        os.environ.pop("HYPERSWITCH_KEY", None)

    database = client.app.state.settings.database_url.removeprefix("sqlite:///")
    with sqlite3.connect(database) as connection:
        connection.execute(
            "INSERT INTO admin_users (id, username, password_hash, admin_role, created_at, key_hash, key_fingerprint, key_issued_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            ("operator-1", "operator", hash_password("operator-password"), "operator", "2026-11-22T00:00:00+08:00", hash_password(client.app.state.test_admin_key), "test-operator-key", "2026-11-22T00:00:00+08:00"),
        )
    operator = client.post("/api/admin/login", json={"username": "operator", "password": "operator-password"})
    assert operator.status_code == 200
    operator_session = verify_mfa(client, operator.json())
    forbidden = client.post(
        "/api/admin/payment-config",
        headers={"X-Admin-CSRF": operator_session["csrf_token"]},
        json={"updates": {"HYPERSWITCH_KEY": "hs-operator-attempt"}},
    )
    assert forbidden.status_code == 403, forbidden.text
    assert forbidden.json()["code"] == "RBAC_FORBIDDEN"


def test_reviewer_rbac_is_independent_from_license_tiers(client: TestClient):
    assert upload(client, asset_id="rbac-test").status_code == 201
    database = client.app.state.settings.database_url.removeprefix("sqlite:///")
    with sqlite3.connect(database) as connection:
        connection.execute(
            "INSERT INTO admin_users (id, username, password_hash, admin_role, created_at, key_hash, key_fingerprint, key_issued_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            ("reviewer-1", "reviewer", hash_password("reviewer-password"), "reviewer", "2026-11-03T00:00:00+08:00", hash_password(client.app.state.test_admin_key), "test-reviewer-key", "2026-11-03T00:00:00+08:00"),
        )
    response = client.post("/api/admin/login", json={"username": "reviewer", "password": "reviewer-password"})
    assert response.status_code == 200
    csrf = verify_mfa(client, response.json())["csrf_token"]
    headers = {"X-Admin-CSRF": csrf}
    forbidden = client.put("/api/admin/payment", headers=headers, json={})
    assert forbidden.status_code == 403
    assert forbidden.json()["code"] == "RBAC_FORBIDDEN"
    assert client.post("/api/admin/assets/rbac-test/review", headers=headers, json={"status": "approved", "note": "reviewer"}).status_code == 200


def test_admin_console_is_served_without_node_and_audit_is_real(client: TestClient, auth_headers):
    login(client)
    page = client.get("/admin", follow_redirects=True)
    assert page.status_code == 200
    assert "Marguerite" in page.text
    assert client.get("/admin/admin.js").status_code == 200
    upload(client, bundle_bytes(), asset_id="audit-test")
    audit = client.get("/api/admin/audit", headers=auth_headers).json()
    assert any(item["action"] == "asset.upload" and item["target"] == "audit-test" for item in audit)
    uploaded = next(item for item in audit if item["action"] == "asset.upload")
    assert uploaded["admin_user_id"] == "bearer"
    assert uploaded["object_type"] == "asset"
    assert uploaded["ip"]
    assert len(uploaded["request_summary_hash"]) == 64
    script = client.get("/admin/admin.js").text
    assert "SMTP_NOT_CONFIGURED" in script
    assert "PAYMENT_NOT_CONFIGURED" in script
    assert "disabled" in script
    assert "/api/admin/users" in script
    assert "data-revoke-tier" in script
    assert "data-notify" in script
    assert "data-save-visibility" in script
    downloads = client.get("/api/admin/downloads", headers=auth_headers)
    assert downloads.status_code == 200
    assert downloads.json() == []
