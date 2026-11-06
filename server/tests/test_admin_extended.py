from __future__ import annotations

import json
import sqlite3

from fastapi.testclient import TestClient

from app.email_templates import render_email
from app.auth import hash_password
from test_api import bundle_bytes, metadata, upload


def login(client: TestClient) -> str:
    response = client.post("/api/admin/login", json={"password": "test-password"})
    assert response.status_code == 200, response.text
    return response.json()["csrf_token"]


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
        "note": "示例，待所有者确认",
    })
    assert response.status_code == 200
    tiers = client.get("/api/license-tiers").json()
    assert next(item for item in tiers if item["id"] == "personal_commercial")["price"] == 49
    exported = json.loads((tmp_path / "data" / "license-tiers.json").read_text(encoding="utf-8"))
    assert next(item for item in exported if item["id"] == "personal_commercial")["name"] == "个人 Pro 展示"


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


def test_payment_placeholder_is_honest_and_masks_secret(client: TestClient, auth_headers):
    response = client.post("/api/payments/wechat/orders", json={"amount": 100})
    assert response.status_code == 503
    assert response.json()["code"] == "PAYMENT_NOT_CONFIGURED"
    configured = client.put("/api/admin/payment", headers=auth_headers, json={
        "mchid": "example-mchid",
        "appid": "example-appid",
        "api_v3_key": "test-only-api-v3-key",
        "cert_path": "/example/nonexistent.pem",
        "cert_serial": "example-serial",
        "notify_url": "https://example.invalid/api/payments/wechat/notify",
    })
    assert configured.status_code == 200
    visible = client.get("/api/admin/payment", headers=auth_headers).json()
    assert visible["api_v3_key_configured"] is True
    assert "test-only-api-v3-key" not in json.dumps(visible)
    assert client.post("/api/payments/wechat/orders", json={"amount": 100}).status_code == 501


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


def test_reviewer_rbac_is_independent_from_license_tiers(client: TestClient):
    assert upload(client, asset_id="rbac-test").status_code == 201
    database = client.app.state.settings.database_url.removeprefix("sqlite:///")
    with sqlite3.connect(database) as connection:
        connection.execute(
            "INSERT INTO admin_users (id, username, password_hash, admin_role, created_at) VALUES (?, ?, ?, ?, ?)",
            ("reviewer-1", "reviewer", hash_password("reviewer-password"), "reviewer", "2026-11-03T00:00:00+08:00"),
        )
    response = client.post("/api/admin/login", json={"username": "reviewer", "password": "reviewer-password"})
    assert response.status_code == 200
    csrf = response.json()["csrf_token"]
    headers = {"X-Admin-CSRF": csrf}
    forbidden = client.put("/api/admin/payment", headers=headers, json={})
    assert forbidden.status_code == 403
    assert forbidden.json()["code"] == "RBAC_FORBIDDEN"
    assert client.post("/api/admin/assets/rbac-test/review", headers=headers, json={"status": "approved", "note": "reviewer"}).status_code == 200


def test_admin_console_is_served_without_node_and_audit_is_real(client: TestClient, auth_headers):
    page = client.get("/admin")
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
