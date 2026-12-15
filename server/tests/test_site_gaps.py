"""官网合并回传的五项服务端缺口（2026-11-14）。

锁定的事实：
  · /api/session 与 /api/v1/auth/session 匿名返回 200 + anonymous，不靠 401；
  · 用户资料 display_name/avatar 从注册默认值到接口序列化、自改、后台改都真实落库；
  · SMTP 未配置时注册/找回在写库前返回可读 503，且启动/健康检查能看见状态；
  · /api/campaigns 的描述/CTA/折扣来自 campaigns 表，不是接口拼的示例值。
"""
from __future__ import annotations

import re
from pathlib import Path

PASSWORD = "correct horse battery"
REPO_ROOT = Path(__file__).resolve().parents[2]


def test_public_login_email_validator_accepts_normal_addresses():
    """Regression: the inline JS regex was double-escaped and rejected every email.

    This checks the literal shipped source, not a Python reimplementation of the
    form. Browser E2E on production additionally submitted a real registration.
    """
    html = (REPO_ROOT / "website" / "login.html").read_text(encoding="utf-8")
    match = re.search(r"if \(email && !(/\^.*?\$)/\.test\(email\.value\.trim\(\)\)\)", html)
    assert match, "login.html email validator not found"
    source = match.group(1)
    assert "\\\\s" not in source, f"double-escaped whitespace class: {source}"
    pattern = re.compile(source[1:-1])
    assert pattern.match("user@example.com")
    assert not pattern.match("not-an-email")


def _register(client, email: str, display_name: str = ""):
    payload = {"email": email, "password": PASSWORD, "org_name": "Gap Org", "device_name": "pytest"}
    if display_name:
        payload["display_name"] = display_name
    payload["agreements"] = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    response = client.post("/api/v1/auth/register", json=payload)
    assert response.status_code == 201, response.text
    data = response.json()
    return data, {"X-CSRF-Token": data["csrf_token"]}


def test_public_session_probe_reports_anonymous_without_401(client):
    for path in ("/api/session", "/api/v1/auth/session"):
        response = client.get(path)
        assert response.status_code == 200, f"{path}: {response.text}"
        body = response.json()
        assert body["authenticated"] is False
        assert body["user"] is None and body["memberships"] == []
        assert body["reason"] == "no_credential"

    data, _csrf = _register(client, "session-probe@example.invalid")
    probe = client.get("/api/session")
    assert probe.status_code == 200
    body = probe.json()
    assert body["authenticated"] is True
    assert body["user"]["email"] == "session-probe@example.invalid"
    assert body["user"]["display_name"] == "session-probe"
    assert body["user"]["avatar"] == ""
    assert body["memberships"][0]["org_id"] == data["memberships"][0]["org_id"]

    client.cookies.clear()
    stale = client.get("/api/session")
    assert stale.status_code == 200
    assert stale.json()["authenticated"] is False


def test_profile_fields_are_serialized_and_editable_by_user_and_admin(client, auth_headers):
    data, csrf = _register(client, "profile@example.invalid", display_name="初始展示名")
    user_id = data["user"]["id"]
    org_id = data["memberships"][0]["org_id"]
    assert data["user"]["display_name"] == "初始展示名"
    assert data["user"]["avatar"] == ""

    updated = client.patch("/api/v1/auth/me/profile", headers=csrf, json={
        "display_name": "  新 展示 名  ", "avatar": "https://cdn.example.invalid/a.png",
    })
    assert updated.status_code == 200, updated.text
    assert updated.json()["user"]["display_name"] == "新 展示 名"
    assert updated.json()["user"]["avatar"] == "https://cdn.example.invalid/a.png"

    me = client.get("/api/v1/auth/me")
    assert me.status_code == 200, me.text
    assert me.json()["user"]["display_name"] == "新 展示 名"

    rejected = client.patch("/api/v1/auth/me/profile", headers=csrf, json={
        "avatar": "javascript:alert(1)",
    })
    assert rejected.status_code == 422
    assert rejected.json()["code"] == "AVATAR_INVALID"

    listed = client.get("/api/admin/billing/users?q=profile@example.invalid", headers=auth_headers)
    assert listed.status_code == 200, listed.text
    assert listed.json()[0]["display_name"] == "新 展示 名"

    admin_update = client.put(
        f"/api/admin/billing/users/{user_id}/profile", headers=auth_headers,
        json={"display_name": "后台改名", "avatar": "data:image/png;base64,iVBORw0KGgo="},
    )
    assert admin_update.status_code == 200, admin_update.text
    assert admin_update.json()["user"]["display_name"] == "后台改名"

    detail = client.get(f"/api/admin/billing/orgs/{org_id}", headers=auth_headers)
    assert detail.status_code == 200, detail.text
    member = next(row for row in detail.json()["members"] if row["user_id"] == user_id)
    assert member["display_name"] == "后台改名"
    assert member["avatar"].startswith("data:image/png;base64,")


def test_smtp_unconfigured_is_readable_and_never_silently_dropped(client, monkeypatch):
    monkeypatch.setenv("MT_MAIL_MODE", "smtp")
    monkeypatch.delenv("SMTP_HOST", raising=False)
    monkeypatch.delenv("SMTP_FROM", raising=False)

    blocked = client.post("/api/v1/auth/register", json={
        "email": "smtp-gap@example.invalid", "password": PASSWORD, "org_name": "SMTP Gap",
    })
    assert blocked.status_code == 503, blocked.text
    body = blocked.json()
    assert body["code"] == "SMTP_NOT_CONFIGURED"
    assert "SMTP_HOST" in blocked.text and "MT_MAIL_MODE=sandbox" in blocked.text

    health = client.get("/api/health")
    assert health.status_code == 200
    mail = health.json()["mail"]
    assert mail["mode"] == "smtp" and mail["ready"] is False
    assert "SMTP_HOST" in mail["detail"]

    # 找回密码对已注册/未注册邮箱返回同一条 503，避免枚举。
    for email in ("nobody@example.invalid", "smtp-gap@example.invalid"):
        reset = client.post("/api/v1/auth/password/forgot", json={"email": email})
        assert reset.status_code == 503, reset.text
        assert reset.json()["code"] == "SMTP_NOT_CONFIGURED"

    monkeypatch.setenv("MT_MAIL_MODE", "sandbox")
    ok = client.post("/api/v1/auth/register", json={
        "email": "smtp-sandbox@example.invalid", "password": PASSWORD, "org_name": "Sandbox",
        "agreements": [
            {"code": item["code"], "version": item["version"]}
            for item in client.get("/api/eco/agreements?context=register").json()["items"]
        ],
    })
    assert ok.status_code == 201, ok.text
    delivery = ok.json()["delivery"]
    assert delivery["mode"] == "sandbox"
    assert "debug_url" in delivery and "warning" in delivery


def test_campaign_description_cta_and_discount_come_from_database(client, auth_headers):
    payload = {
        "id": "cmp_gap_check", "title": "秋季升级", "start": "2026-01-01T00:00:00+08:00",
        "end": "2027-01-01T00:00:00+08:00", "scope": "all",
        "visible_pages": ["/index.html"], "note": "内部备注",
        "description": "数据库里的活动描述", "cta_label": "立即升级",
        "cta_url": "/#pricing", "discount_percent": 15,
        "discount_code": "AUTUMN15", "discount_note": "首年 85 折",
    }
    created = client.post("/api/admin/campaigns", headers=auth_headers, json=payload)
    assert created.status_code == 201, created.text

    public = client.get("/api/campaigns?page=/index.html")
    assert public.status_code == 200, public.text
    row = next(item for item in public.json() if item["id"] == "cmp_gap_check")
    assert row["description"] == "数据库里的活动描述"
    assert row["cta_label"] == "立即升级" and row["cta_url"] == "/#pricing"
    assert row["discount_percent"] == 15
    assert row["discount_code"] == "AUTUMN15" and row["discount_note"] == "首年 85 折"

    updated = client.put("/api/admin/campaigns/cmp_gap_check", headers=auth_headers, json={
        **payload, "description": "改过的描述", "discount_percent": 20,
    })
    assert updated.status_code == 200, updated.text
    public = client.get("/api/campaigns?page=/index.html").json()
    row = next(item for item in public if item["id"] == "cmp_gap_check")
    assert row["description"] == "改过的描述" and row["discount_percent"] == 20

    bad = client.post("/api/admin/campaigns", headers=auth_headers, json={
        **payload, "id": "cmp_bad_cta", "cta_url": "javascript:alert(1)",
    })
    assert bad.status_code == 422, bad.text
