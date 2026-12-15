from __future__ import annotations

import sqlite3
from urllib.parse import parse_qs, urlparse

PASSWORD = "correct horse battery"
NEW_PASSWORD = "another correct horse"


def admin_headers(client) -> dict[str, str]:
    login = client.post("/api/admin/login", json={"username": "owner", "password": "test-password"})
    assert login.status_code == 200, login.text
    pending = login.json()
    verified = client.post(
        "/api/admin/login/key", json={"key": client.app.state.test_admin_key},
        headers={"X-Admin-CSRF": pending["csrf_token"]},
    )
    assert verified.status_code == 200, verified.text
    return {"X-Admin-CSRF": verified.json()["csrf_token"]}


def register(client, email: str = "account@example.invalid", org_name: str = "Account Org") -> dict:
    response = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": org_name, "device_name": "pytest",
        "agreements": [
            {"code": item["code"], "version": item["version"]}
            for item in client.get("/api/eco/agreements?context=register").json()["items"]
        ],
    })
    assert response.status_code == 201, response.text
    return response.json()


def delivery_token(delivery: dict) -> str:
    url = delivery["debug_url"]
    return parse_qs(urlparse(url).query)["token"][0]


def csrf(identity: dict) -> dict[str, str]:
    return {"X-CSRF-Token": identity["csrf_token"]}


def trial_order_id(client, org_id: str) -> str:
    """注册即授的 $0 试用订单 id（bec1cb7f 契约：mt_orders.trial_id 非空行）。"""
    db_path = client.app.state.settings.database_url.removeprefix("sqlite:///")
    with sqlite3.connect(db_path) as connection:
        row = connection.execute(
            "SELECT id FROM mt_orders WHERE org_id=? AND trial_id IS NOT NULL", (org_id,),
        ).fetchone()
    assert row is not None, "注册必须自带试用订单"
    return row[0]


def test_personal_registration_needs_no_org_name(mt_client):
    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in mt_client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    personal = mt_client.post("/api/v1/auth/register", json={
        "email": "personal-only@example.invalid", "password": PASSWORD,
        "kind": "personal", "org_name": "", "display_name": "小明", "device_name": "pytest",
        "agreements": agreements,
    })
    assert personal.status_code == 201, personal.text
    membership = personal.json()["memberships"][0]
    assert membership["org_kind"] == "personal"
    assert membership["org_name"] == "小明的个人空间"

    overview = mt_client.get("/api/v1/me/overview").json()
    assert overview["orgs"][0]["kind"] == "personal"
    assert overview["orgs"][0]["name"] == "小明的个人空间"

    missing_name = mt_client.post("/api/v1/auth/register", json={
        "email": "team-missing-name@example.invalid", "password": PASSWORD,
        "kind": "organization", "org_name": "", "device_name": "pytest",
        "agreements": agreements,
    })
    assert missing_name.status_code == 422, missing_name.text


def test_register_verify_login_and_personal_overview(mt_client):
    identity = register(mt_client)
    assert identity["delivery"]["mode"] == "sandbox"
    org_id = identity["memberships"][0]["org_id"]

    verified = mt_client.post("/api/v1/auth/verify-email", json={"token": delivery_token(identity["delivery"])})
    assert verified.status_code == 200, verified.text
    assert verified.json()["verified"] is True

    login = mt_client.post("/api/v1/auth/login", json={
        "email": "account@example.invalid", "password": PASSWORD, "device_name": "second-device",
    })
    assert login.status_code == 200, login.text
    me = mt_client.get("/api/v1/auth/me")
    assert me.status_code == 200, me.text
    assert me.json()["user"]["email_verified_at_ms"] is not None

    overview = mt_client.get("/api/v1/me/overview")
    assert overview.status_code == 200, overview.text
    body = overview.json()
    assert body["user"]["email"] == "account@example.invalid"
    org = body["orgs"][0]
    assert org["org_id"] == org_id
    assert org["role"] == "owner"
    assert org["tier"]["id"] == "personal_noncommercial"
    assert org["balance"]["balance_minor"] == 0
    # 个人中心必须直接带出生效能力键，口径与 /orgs/{org_id}/features 一致（同为 effective()）。
    assert "workbench.chat" in org["features"]
    effective = mt_client.get(f"/api/v1/orgs/{org_id}/features").json()
    assert org["features"] == [item["feature_key"] for item in effective if item["enabled"]]
    assert org["quota"] == [] or all("available" in item for item in org["quota"])
    # 注册即授 30 天试用（bec1cb7f）：新组织自带一张 $0 已支付试用订单，不是空列表。
    assert len(org["orders"]) == 1
    trial_order = org["orders"][0]
    assert trial_order["plan_code"] == "trial"
    assert trial_order["amount_minor"] == 0
    assert trial_order["status"] == "paid"
    assert any(session["device_name"] == "second-device" for session in body["sessions"])


def test_register_is_rate_limited_per_ip(mt_client):
    for index in range(5):
        register(mt_client, email=f"rate-{index}@example.invalid", org_name=f"Rate {index}")
    blocked = mt_client.post("/api/v1/auth/register", json={
        "email": "rate-5@example.invalid", "password": PASSWORD, "org_name": "Rate 5", "device_name": "pytest",
    })
    assert blocked.status_code == 429, blocked.text
    assert blocked.json()["code"] == "REGISTER_RATE_LIMITED"


def test_logged_in_user_can_resend_verification_from_account(mt_client):
    identity = register(mt_client, email="resend@example.invalid", org_name="Resend Org")
    headers = csrf(identity)

    assert mt_client.post("/api/v1/auth/send-verification").status_code == 403

    # 注册时已生成一封验证邮件，60 秒冷却内不允许连续轰炸。
    blocked = mt_client.post("/api/v1/auth/send-verification", headers=headers)
    assert blocked.status_code == 429, blocked.text
    assert blocked.json()["code"] == "EMAIL_RATE_LIMITED"

    db_path = mt_client.app.state.settings.database_url.removeprefix("sqlite:///")
    with sqlite3.connect(db_path) as connection:
        connection.execute(
            "UPDATE mt_email_tokens SET created_at_ms=created_at_ms-120000 WHERE user_id=? AND purpose='verify'",
            (identity["user"]["id"],),
        )
        connection.commit()

    sent = mt_client.post("/api/v1/auth/send-verification", headers=headers)
    assert sent.status_code == 200, sent.text
    assert sent.json()["sent"] is True
    assert sent.json()["delivery"]["mode"] == "sandbox"

    verified = mt_client.post(
        "/api/v1/auth/verify-email", json={"token": delivery_token(sent.json()["delivery"])}
    )
    assert verified.status_code == 200, verified.text
    me = mt_client.get("/api/v1/auth/me")
    assert me.status_code == 200, me.text
    assert me.json()["user"]["email_verified_at_ms"] is not None

    already = mt_client.post("/api/v1/auth/send-verification", headers=headers)
    assert already.status_code == 200, already.text
    assert already.json()["already_verified"] is True


def test_admin_can_send_verification_and_reset_mail(mt_client):
    register(mt_client, email="mailer@example.invalid", org_name="Mailer")
    headers = admin_headers(mt_client)

    verification = mt_client.post("/api/admin/email/verification", json={"email": "mailer@example.invalid"}, headers=headers)
    assert verification.status_code == 200, verification.text
    assert verification.json()["delivery"]["mode"] == "sandbox"

    reset = mt_client.post("/api/admin/email/password-reset", json={"email": "mailer@example.invalid"}, headers=headers)
    assert reset.status_code == 200, reset.text
    token = delivery_token(reset.json()["delivery"])
    changed = mt_client.post("/api/v1/auth/password/reset", json={"token": token, "password": NEW_PASSWORD})
    assert changed.status_code == 200, changed.text

    assert mt_client.post("/api/v1/auth/login", json={
        "email": "mailer@example.invalid", "password": PASSWORD, "device_name": "pytest",
    }).status_code == 401
    assert mt_client.post("/api/v1/auth/login", json={
        "email": "mailer@example.invalid", "password": NEW_PASSWORD, "device_name": "pytest",
    }).status_code == 200


def test_email_templates_validate_preview_and_log_failures(mt_client, monkeypatch):
    # SMTP 配置以进程环境变量为准；其它用例可能已写入，这里显式清空以保证“未配置”分支可复现。
    for name in ("SMTP_HOST", "SMTP_PORT", "SMTP_FROM"):
        monkeypatch.delenv(name, raising=False)
    headers = admin_headers(mt_client)
    listing = mt_client.get("/api/admin/email/templates", headers=headers)
    assert listing.status_code == 200, listing.text
    assert {item["kind"] for item in listing.json()} == {
        "registration_verification", "review_notification", "invite", "marketing",
    }

    invalid = mt_client.put("/api/admin/email/templates/marketing", headers=headers, json={
        "subject": "自定义", "body": "内容 {content} {unknown_variable}",
    })
    assert invalid.status_code == 422, invalid.text
    assert invalid.json()["code"] == "EMAIL_TEMPLATE_VARIABLE_INVALID"

    missing = mt_client.put("/api/admin/email/templates/marketing", headers=headers, json={
        "subject": "自定义", "body": "只有内容 {content}",
    })
    assert missing.status_code == 422
    assert missing.json()["code"] == "EMAIL_TEMPLATE_VARIABLE_INVALID"

    saved = mt_client.put("/api/admin/email/templates/marketing", headers=headers, json={
        "subject": "自定义主题", "body": "{content}\n\n退订：{unsubscribe_url}",
    })
    assert saved.status_code == 200, saved.text
    assert saved.json()["source"] == "custom"

    preview = mt_client.post("/api/admin/email/templates/marketing/preview", headers=headers, json={
        "data": {"content": "今晚更新", "unsubscribe_url": "https://example.invalid/u"},
    })
    assert preview.status_code == 200, preview.text
    assert "今晚更新" in preview.json()["body"]
    assert preview.json()["subject"] == "自定义主题"

    failed = mt_client.post("/api/admin/email/send", headers=headers, json={
        "type": "registration_verification", "recipient": "someone@example.invalid", "data": {"code": "123456"},
    })
    assert failed.status_code == 503, failed.text
    assert failed.json()["code"] == "SMTP_NOT_CONFIGURED"
    logs = mt_client.get("/api/admin/email/logs", headers=headers).json()
    assert logs[0]["result"] == "failed"
    assert logs[0]["failure_reason"] == "SMTP_NOT_CONFIGURED"


def test_recharge_switch_and_sandbox_topup(mt_client, monkeypatch):
    identity = register(mt_client, email="recharge@example.invalid", org_name="Recharge")
    org_id = identity["memberships"][0]["org_id"]

    status = mt_client.get(f"/api/v1/orgs/{org_id}/recharge")
    assert status.status_code == 200, status.text
    assert status.json()["enabled"] is False
    assert status.json()["code"] == "RECHARGE_DISABLED"

    closed = mt_client.post(f"/api/v1/orgs/{org_id}/recharge", json={"amount_minor": 1000}, headers=csrf(identity))
    assert closed.status_code == 503, closed.text
    assert closed.json()["code"] == "RECHARGE_DISABLED"
    assert closed.json()["error"] == "充值通道未开放"

    monkeypatch.setenv("MARGUERITE_RECHARGE_ENABLED", "true")
    opened = mt_client.post(f"/api/v1/orgs/{org_id}/recharge", json={
        "amount_minor": 1000, "idempotency_key": "sandbox-topup-1",
    }, headers=csrf(identity))
    assert opened.status_code == 201, opened.text
    assert opened.json()["balance_minor"] == 1000
    assert opened.json()["mode"] == "sandbox"

    duplicate = mt_client.post(f"/api/v1/orgs/{org_id}/recharge", json={
        "amount_minor": 1000, "idempotency_key": "sandbox-topup-1",
    }, headers=csrf(identity))
    assert duplicate.status_code == 201, duplicate.text
    assert duplicate.json()["duplicate"] is True
    assert duplicate.json()["balance_minor"] == 1000
    assert mt_client.get(f"/api/v1/orgs/{org_id}/balance").json()["balance_minor"] == 1000


def test_order_uses_balance_and_admin_adjust_never_goes_negative(mt_client, monkeypatch):
    identity = register(mt_client, email="balance@example.invalid", org_name="Balance")
    org_id = identity["memberships"][0]["org_id"]
    monkeypatch.setenv("MARGUERITE_RECHARGE_ENABLED", "true")
    topup = mt_client.post(f"/api/v1/orgs/{org_id}/recharge", json={
        "amount_minor": 5000, "idempotency_key": "balance-seed",
    }, headers=csrf(identity))
    assert topup.status_code == 201, topup.text

    order = mt_client.post(f"/api/v1/orgs/{org_id}/orders", json={
        "plan_code": "cloud_starter", "provider": "sandbox",
    }, headers={**csrf(identity), "Idempotency-Key": "balance-order"})
    assert order.status_code == 201, order.text
    assert order.json()["balance_applied_minor"] == 3900
    assert order.json()["payable_minor"] == 0
    assert mt_client.get(f"/api/v1/orgs/{org_id}/balance").json()["balance_minor"] == 1100
    # 订单列表 = 新购订单 + 注册试用订单（created_at 倒序，新购在前）。
    assert [item["id"] for item in mt_client.get(f"/api/v1/orgs/{org_id}/orders").json()] == [
        order.json()["id"], trial_order_id(mt_client, org_id),
    ]

    headers = admin_headers(mt_client)
    added = mt_client.post(f"/api/admin/billing/orgs/{org_id}/balance/adjust", json={
        "delta_minor": 200, "reason": "人工补偿", "reason_code": "compensation",
    }, headers=headers)
    assert added.status_code == 200, added.text
    assert added.json()["balance_minor"] == 1300
    assert added.json()["reason_code"] == "compensation"

    blocked = mt_client.post(f"/api/admin/billing/orgs/{org_id}/balance/adjust", json={
        "delta_minor": -5000, "reason": "误操作", "reason_code": "correction",
    }, headers=headers)
    assert blocked.status_code == 409, blocked.text
    assert blocked.json()["code"] == "BALANCE_INSUFFICIENT"
    assert mt_client.get(f"/api/v1/orgs/{org_id}/balance").json()["balance_minor"] == 1300

    audit = mt_client.get("/api/admin/billing/audit", headers=headers).json()
    adjust_rows = [row for row in audit if row["action"] == "balance.adjust"]
    assert adjust_rows
    assert "compensation" in (adjust_rows[0]["after_json"] or "")
    ledger = mt_client.get(f"/api/admin/billing/orgs/{org_id}/ledger", headers=headers)
    assert ledger.status_code == 200, ledger.text


def test_pure_balance_order_works_without_third_party_provider(mt_client, monkeypatch):
    identity = register(mt_client, email="balance-only@example.invalid", org_name="BalanceOnly")
    org_id = identity["memberships"][0]["org_id"]
    monkeypatch.setenv("MARGUERITE_RECHARGE_ENABLED", "true")
    topup = mt_client.post(f"/api/v1/orgs/{org_id}/recharge", json={
        "amount_minor": 5000, "idempotency_key": "balance-only-seed",
    }, headers=csrf(identity))
    assert topup.status_code == 201, topup.text

    paid = mt_client.post(f"/api/v1/orgs/{org_id}/orders", json={
        "plan_code": "cloud_starter", "provider": "balance", "use_balance": True,
    }, headers={**csrf(identity), "Idempotency-Key": "balance-only-paid"})
    assert paid.status_code == 201, paid.text
    assert paid.json()["status"] == "paid"
    assert paid.json()["provider"] == "balance"
    assert paid.json()["balance_applied_minor"] == 3900
    assert paid.json()["payable_minor"] == 0
    assert mt_client.get(f"/api/v1/orgs/{org_id}/balance").json()["balance_minor"] == 1100

    blocked = mt_client.post(f"/api/v1/orgs/{org_id}/orders", json={
        "plan_code": "cloud_enterprise", "provider": "balance", "use_balance": True,
    }, headers={**csrf(identity), "Idempotency-Key": "balance-only-blocked"})
    # 企业档不是余额不足，而是根本不允许自助下单（先于算价门禁）。
    assert blocked.status_code == 409, blocked.text
    assert blocked.json()["code"] == "PLAN_NOT_SELF_SERVE"
    assert mt_client.get(f"/api/v1/orgs/{org_id}/balance").json()["balance_minor"] == 1100
    # 企业档被拒不落单：列表仍只有余额支付单 + 注册试用订单。
    assert [item["id"] for item in mt_client.get(f"/api/v1/orgs/{org_id}/orders").json()] == [
        paid.json()["id"], trial_order_id(mt_client, org_id),
    ]


def test_checkin_is_reserved_behind_default_off_flag(mt_client, monkeypatch):
    identity = register(mt_client, email="checkin@example.invalid", org_name="Checkin")
    org_id = identity["memberships"][0]["org_id"]

    status = mt_client.get(f"/api/v1/orgs/{org_id}/checkin")
    assert status.status_code == 200, status.text
    assert status.json()["enabled"] is False
    assert status.json()["code"] == "CHECKIN_DISABLED"
    denied = mt_client.post(f"/api/v1/orgs/{org_id}/checkin", headers=csrf(identity))
    assert denied.status_code == 404, denied.text
    assert denied.json()["code"] == "CHECKIN_DISABLED"

    monkeypatch.setenv("MARGUERITE_CHECKIN_ENABLED", "true")
    first = mt_client.post(f"/api/v1/orgs/{org_id}/checkin", headers=csrf(identity))
    assert first.status_code == 201, first.text
    assert first.json()["duplicate"] is False
    assert first.json()["checked_in_today"] is True
    assert first.json()["streak"] == 1
    again = mt_client.post(f"/api/v1/orgs/{org_id}/checkin", headers=csrf(identity))
    assert again.status_code == 201, again.text
    assert again.json()["duplicate"] is True
    assert mt_client.get(f"/api/v1/orgs/{org_id}/checkin").json()["total"] == 1


def test_tier_price_update_preserves_note_and_requires_it(mt_client):
    headers = admin_headers(mt_client)
    tiers = mt_client.get("/api/license-tiers").json()
    original = next(item for item in tiers if item["id"] == "personal_commercial")
    assert "首版定价" in original["note"]

    updated = mt_client.put("/api/admin/license-tiers/personal_commercial/price",
                            headers=headers, json={"price": 59})
    assert updated.status_code == 200, updated.text
    assert updated.json()["price"] == 59
    assert updated.json()["note"] == original["note"]

    database = mt_client.app.state.settings.database_url.removeprefix("sqlite:///")
    with sqlite3.connect(database) as connection:
        connection.execute("UPDATE license_tiers SET note='' WHERE id='professional'")
        connection.commit()
    blocked = mt_client.put("/api/admin/license-tiers/professional/price", headers=headers, json={"price": 159})
    assert blocked.status_code == 409, blocked.text
    assert blocked.json()["code"] == "TIER_NOTE_REQUIRED"


def test_support_commercial_is_signed_but_always_disabled(mt_client):
    identity = register(mt_client, email="support@example.invalid", org_name="Support")
    org_id = identity["memberships"][0]["org_id"]
    headers = admin_headers(mt_client)

    granted = mt_client.post("/api/admin/billing/features/grant", json={
        "subject_type": "org", "subject_id": org_id, "feature_key": "support.commercial",
        "enabled": True, "reason": "保留键语义验证",
    }, headers=headers)
    assert granted.status_code == 200, granted.text

    effective = mt_client.get(f"/api/v1/orgs/{org_id}/features")
    assert effective.status_code == 200, effective.text
    item = next(entry for entry in effective.json() if entry["feature_key"] == "support.commercial")
    assert item["enabled"] is False
    assert item["semantics"] == "未启用"

    personal = next(item for item in mt_client.get("/api/license-tiers").json() if item["id"] == "personal_commercial")
    # 恒禁用键只登记，不随档位签发。
    assert "support.commercial" not in personal["feature_keys"]
