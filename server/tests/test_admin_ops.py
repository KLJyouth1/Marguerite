from __future__ import annotations

import json
import os
from concurrent.futures import ThreadPoolExecutor
from contextlib import closing

from app.billing import admin_api
from app.db import connect
from app.multitenant.db import Database
from app.multitenant.payments import SandboxProvider
from app.multitenant.util import new_id, now_ms

PASSWORD = "correct horse battery"


def _register(client, email: str = "ops@example.invalid"):
    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    response = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": "Ops Org", "device_name": "pytest",
        "agreements": agreements,
    })
    assert response.status_code == 201, response.text
    data = response.json()
    return data["user"]["id"], data["memberships"][0]["org_id"], {"X-CSRF-Token": data["csrf_token"]}


def test_model_flow_atomically_creates_channel_and_published_catalog(client, auth_headers):
    response = client.post("/api/admin/model-flow", headers=auth_headers, json={
        "public_id": "marguerite-flow-test",
        "display_name": "Marguerite Flow Test",
        "version": "2026.11",
        "upstream_model": "upstream-chat-test",
        "provider": "test-provider",
        "base_url": "https://api.example.invalid",
        "channel_name": "流程测试渠道",
        "channel_kind": "openai_self_hosted",
        "credential_kind": "env",
        "credential_ref": "TEST_PROVIDER_KEY",
        "release_stage": "preview",
        "context_window": 65536,
        "max_output": 8192,
        "input_micros_per_mtok": 1_000_000,
        "output_micros_per_mtok": 3_000_000,
        "cached_input_micros_per_mtok": 100_000,
        "capabilities": ["stream", "tools"],
        "summary": "用于验证接入与上架是一条事务。",
        "publish": True,
    })
    assert response.status_code == 201, response.text
    data = response.json()
    assert data["published"] is True
    assert data["model"]["status"] == "published"
    assert data["model"]["routable"] is True

    catalog = client.get("/api/store/catalog").json()
    card = next(item for item in catalog["models"] if item["id"] == "marguerite-flow-test")
    assert card["pricing"]["output_micros_per_mtok"] == 3_000_000
    assert "upstream-chat-test" not in json.dumps(catalog, ensure_ascii=False)


def test_model_flow_vault_secret_is_encrypted_and_never_echoed(client, auth_headers, monkeypatch):
    monkeypatch.setenv("GW_SECRET_KEY", "unit-test-gateway-secret-key-32-bytes")
    secret = "sk-live-test-do-not-return"
    response = client.post("/api/admin/model-flow", headers=auth_headers, json={
        "public_id": "marguerite-vault-test",
        "display_name": "Vault Test",
        "version": "2026.11",
        "upstream_model": "upstream-vault-test",
        "provider": "vault-provider",
        "base_url": "https://api.example.invalid",
        "channel_name": "密钥库测试渠道",
        "channel_kind": "openai_self_hosted",
        "credential_kind": "vault",
        "credential_secret": secret,
        "context_window": 32768,
        "max_output": 4096,
        "capabilities": ["stream"],
        "publish": False,
    })
    assert response.status_code == 201, response.text
    assert secret not in response.text
    channel_id = response.json()["channel"]["id"]

    flow = client.get("/api/admin/model-flow", headers=auth_headers)
    assert flow.status_code == 200, flow.text
    assert secret not in flow.text
    channel = next(item for item in flow.json()["channels"] if item["id"] == channel_id)
    assert channel["credential_kind"] == "vault"
    assert channel["has_secret"] is True

    from app.gateway.secrets import open_sealed
    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        row = connection.execute(
            "SELECT credential_secret FROM gw_channels WHERE id=?", (channel_id,)
        ).fetchone()
    assert row is not None
    assert row["credential_secret"]
    assert row["credential_secret"] != secret
    assert open_sealed(row["credential_secret"]) == secret

    rotated = "sk-rotated-test-key"
    updated = client.post(
        f"/api/admin/model-flow/channels/{channel_id}/credential",
        headers=auth_headers,
        json={"credential_kind": "vault", "credential_secret": rotated},
    )
    assert updated.status_code == 200, updated.text
    assert rotated not in updated.text
    assert updated.json()["channel"]["has_secret"] is True
    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        stored = connection.execute(
            "SELECT credential_secret FROM gw_channels WHERE id=?", (channel_id,)
        ).fetchone()["credential_secret"]
    assert open_sealed(stored) == rotated

    retained = client.post(
        f"/api/admin/model-flow/channels/{channel_id}/credential",
        headers=auth_headers,
        json={"credential_kind": "vault", "credential_secret": ""},
    )
    assert retained.status_code == 200, retained.text
    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        still = connection.execute(
            "SELECT credential_secret FROM gw_channels WHERE id=?", (channel_id,)
        ).fetchone()["credential_secret"]
    assert open_sealed(still) == rotated


def test_probe_unsaved_channel_does_not_write(client, auth_headers, monkeypatch):
    monkeypatch.setenv("GW_SECRET_KEY", "unit-test-gateway-secret-key-32-bytes")
    byok = client.post("/api/admin/model-flow/probe", headers=auth_headers, json={
        "provider": "probe-provider", "base_url": "https://api.example.invalid",
        "channel_kind": "openai_byok", "credential_kind": "none",
    })
    assert byok.status_code == 200, byok.text
    assert byok.json()["ok"] is None
    assert "BYOK" in byok.json()["message"]

    missing_ref = client.post("/api/admin/model-flow/probe", headers=auth_headers, json={
        "provider": "probe-provider", "base_url": "https://api.example.invalid",
        "channel_kind": "openai_self_hosted", "credential_kind": "env", "credential_ref": "",
    })
    assert missing_ref.status_code == 422, missing_ref.text
    assert missing_ref.json()["code"] == "CREDENTIAL_REF_REQUIRED"

    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        count = connection.execute(
            "SELECT COUNT(*) AS n FROM gw_channels WHERE name=?", ("保存前连接测试",)
        ).fetchone()["n"]
    assert int(count) == 0


def test_credential_update_to_none_clears_old_reference(client, auth_headers):
    created = client.post("/api/admin/model-flow", headers=auth_headers, json={
        "public_id": "marguerite-clear-credential",
        "display_name": "Clear Credential",
        "version": "2026.11",
        "upstream_model": "upstream-clear-credential",
        "provider": "clear-provider",
        "base_url": "https://api.example.invalid",
        "channel_kind": "openai_self_hosted",
        "credential_kind": "env",
        "credential_ref": "OLD_ENV_KEY",
        "context_window": 32768,
        "max_output": 4096,
        "capabilities": ["stream"],
        "publish": False,
    })
    assert created.status_code == 201, created.text
    channel_id = created.json()["channel"]["id"]
    updated = client.post(
        f"/api/admin/model-flow/channels/{channel_id}/credential",
        headers=auth_headers,
        json={"credential_kind": "none", "credential_ref": ""},
    )
    assert updated.status_code == 200, updated.text
    assert updated.json()["channel"]["credential_kind"] == "none"
    assert updated.json()["channel"]["credential_ref"] == ""


def test_model_flow_rejects_invalid_credential_combinations(client, auth_headers, monkeypatch):
    monkeypatch.setenv("GW_SECRET_KEY", "unit-test-gateway-secret-key-32-bytes")
    base = {
        "display_name": "Credential Validation",
        "version": "2026.11",
        "upstream_model": "upstream-credential-validation",
        "provider": "validation-provider",
        "base_url": "https://api.example.invalid",
        "channel_kind": "openai_self_hosted",
        "context_window": 32768,
        "max_output": 4096,
        "capabilities": ["stream"],
        "publish": False,
    }
    cases = [
        ("marguerite-cred-vault", {"credential_kind": "vault", "credential_secret": ""}, "CREDENTIAL_SECRET_REQUIRED"),
        ("marguerite-cred-env", {"credential_kind": "env", "credential_ref": ""}, "CREDENTIAL_REF_REQUIRED"),
        ("marguerite-cred-none", {"credential_kind": "none", "credential_ref": "SOME_KEY"}, "CREDENTIAL_UNEXPECTED"),
    ]
    for public_id, auth, code in cases:
        response = client.post(
            "/api/admin/model-flow", headers=auth_headers,
            json={**base, "public_id": public_id, **auth},
        )
        assert response.status_code == 422, response.text
        assert response.json()["code"] == code


def test_model_flow_vault_requires_server_encryption_key(client, auth_headers, monkeypatch):
    monkeypatch.delenv("GW_SECRET_KEY", raising=False)
    response = client.post("/api/admin/model-flow", headers=auth_headers, json={
        "public_id": "marguerite-no-gw-key",
        "display_name": "No GW Key",
        "version": "2026.11",
        "upstream_model": "upstream-no-gw-key",
        "provider": "no-key-provider",
        "base_url": "https://api.example.invalid",
        "channel_kind": "openai_self_hosted",
        "credential_kind": "vault",
        "credential_secret": "sk-must-not-be-stored",
        "context_window": 32768,
        "max_output": 4096,
        "capabilities": ["stream"],
        "publish": False,
    })
    assert response.status_code == 503, response.text
    assert response.json()["code"] == "GW_SECRET_KEY_MISSING"


def test_channel_settings_update_preserves_routes_and_credentials(client, auth_headers):
    created = client.post("/api/admin/model-flow", headers=auth_headers, json={
        "public_id": "marguerite-channel-edit",
        "display_name": "Channel Edit",
        "version": "2026.11",
        "upstream_model": "upstream-channel-edit",
        "provider": "channel-edit-provider",
        "base_url": "https://old.example.invalid/v1",
        "channel_name": "可编辑渠道",
        "channel_kind": "openai_self_hosted",
        "credential_kind": "env",
        "credential_ref": "CHANNEL_EDIT_KEY",
        "context_window": 32768,
        "max_output": 4096,
        "capabilities": ["stream"],
        "publish": False,
    })
    assert created.status_code == 201, created.text
    channel_id = created.json()["channel"]["id"]

    updated = client.put(
        f"/api/gateway/admin/channels/{channel_id}", headers=auth_headers,
        json={
            "name": "重命名渠道", "provider": "channel-edit-provider",
            "base_url": "https://new.example.invalid/v1", "priority": 7, "weight": 3,
            "enabled": False,
        },
    )
    assert updated.status_code == 200, updated.text
    assert updated.json()["name"] == "重命名渠道"
    assert updated.json()["base_url"].endswith("/v1")
    assert updated.json()["priority"] == 7
    assert updated.json()["weight"] == 3
    assert updated.json()["enabled"] is False
    assert updated.json()["models"][0]["public_id"] == "marguerite-channel-edit"
    assert updated.json()["credential_kind"] == "env"
    assert updated.json()["credential_ref"] == "CHANNEL_EDIT_KEY"

    flow = client.get("/api/admin/model-flow", headers=auth_headers)
    assert flow.status_code == 200, flow.text
    channel = next(item for item in flow.json()["channels"] if item["id"] == channel_id)
    assert channel["priority"] == 7
    assert channel["weight"] == 3
    assert channel["enabled"] is False


def test_model_catalog_edit_updates_public_card(client, auth_headers):
    created = client.post("/api/admin/model-flow", headers=auth_headers, json={
        "public_id": "marguerite-catalog-edit",
        "display_name": "Catalog Edit",
        "version": "2026.11",
        "upstream_model": "upstream-catalog-edit",
        "provider": "catalog-edit-provider",
        "base_url": "https://api.example.invalid",
        "channel_kind": "openai_self_hosted",
        "credential_kind": "none",
        "context_window": 32768,
        "max_output": 4096,
        "capabilities": ["stream"],
        "publish": True,
    })
    assert created.status_code == 201, created.text

    edited = client.put(
        "/api/commerce/admin/models/marguerite-catalog-edit", headers=auth_headers,
        json={
            "display_name": "Marguerite Catalog Edited",
            "version": "2026.12",
            "context_window": 65536,
            "max_output": 8192,
            "capabilities": ["stream", "tools", "json"],
            "summary": "编辑后的公开说明",
            "pricing": {
                "input_micros_per_mtok": 2_000_000,
                "output_micros_per_mtok": 5_000_000,
                "cached_input_micros_per_mtok": 500_000,
            },
        },
    )
    assert edited.status_code == 200, edited.text
    assert edited.json()["version"] == "2026.12"
    assert edited.json()["pricing"]["output_micros_per_mtok"] == 5_000_000

    catalog = client.get("/api/store/catalog").json()
    card = next(item for item in catalog["models"] if item["id"] == "marguerite-catalog-edit")
    assert card["display_name"] == "Marguerite Catalog Edited"
    assert card["version"] == "2026.12"
    assert card["context_window"] == 65536
    assert card["pricing"]["cached_input_micros_per_mtok"] == 500_000


def test_publish_requires_an_enabled_route(client, auth_headers):
    created = client.post("/api/commerce/admin/models", headers=auth_headers, json={
        "id": "marguerite-unrouted-test",
        "display_name": "Unrouted",
        "version": "2026.11",
        "pricing": {"input_micros_per_mtok": 1, "output_micros_per_mtok": 1},
    })
    assert created.status_code == 201, created.text
    published = client.post("/api/admin/model-flow/marguerite-unrouted-test/publish", headers=auth_headers)
    assert published.status_code == 409
    assert published.json()["code"] == "MODEL_NOT_ROUTABLE"


def test_finance_usage_splits_input_output_and_actual_amount(client, auth_headers):
    at = now_ms()
    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        connection.execute(
            """INSERT INTO gw_usage
            (id,request_id,org_id,key_id,channel_id,public_model,upstream_provider,upstream_model,
             upstream_version,source_type,prompt_tokens,cached_tokens,completion_tokens,reasoning_tokens,
             total_tokens,usage_source,input_micros_per_mtok,output_micros_per_mtok,amount_micros,
             currency,created_at_ms)
            VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)""",
            (new_id(), new_id(), "org_finance_test", "key_finance", "gwch_finance",
             "marguerite-flow-test", "test-provider", "upstream-chat-test", "2026.11",
             "self_hosted", 1000, 100, 500, 50, 1500, "upstream",
             1_000_000, 3_000_000, 3_500, "CNY", at),
        )
        connection.commit()
    response = client.get("/api/admin/finance/usage?days=7", headers=auth_headers)
    assert response.status_code == 200, response.text
    data = response.json()
    assert data["available"] is True
    assert data["totals"]["prompt_tokens"] == 1000
    assert data["totals"]["completion_tokens"] == 500
    assert data["totals"]["input_micros"] == 1000
    assert data["totals"]["output_micros"] == 1500
    assert data["totals"]["amount_micros"] == 3500
    row = data["rows"][0]
    assert row["cached_tokens"] == 100
    assert row["reasoning_tokens"] == 50
    assert row["amount_micros"] == 3500


def test_paid_plan_grants_monthly_stars_and_reset_cards(client, auth_headers):
    user_id, org_id, csrf = _register(client, email="plan-rewards@example.invalid")
    updated = client.put("/api/admin/billing/plans/cloud_starter", headers=auth_headers, json={
        "price_minor": 1000, "active": True, "monthly_stars": 250, "monthly_reset_cards": 2,
    })
    assert updated.status_code == 200, updated.text
    assert updated.json()["monthly_stars"] == 250
    assert updated.json()["monthly_reset_cards"] == 2

    order = client.post(f"/api/v1/orgs/{org_id}/orders", headers={
        **csrf, "Idempotency-Key": "plan-rewards-order",
    }, json={"plan_code": "cloud_starter", "provider": "sandbox"})
    assert order.status_code == 201, order.text
    callback_headers, body = SandboxProvider("marguerite-sandbox-only").callback(
        order.json(), "plan-rewards-paid", "paid",
    )
    paid = client.post("/api/v1/payments/sandbox/callback", content=body, headers=callback_headers)
    assert paid.status_code == 200, paid.text

    account = client.get(f"/api/v1/orgs/{org_id}/rewards", headers=csrf)
    assert account.status_code == 200, account.text
    data = account.json()
    assert data["star_balance"] == 250
    assert len([card for card in data["cards"] if card["status"] == "issued"]) == 2

    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        ledger = connection.execute(
            "SELECT delta,kind FROM mt_star_ledger WHERE org_id=? AND kind='plan'", (org_id,),
        ).fetchall()
    assert [(row["delta"], row["kind"]) for row in ledger] == [(250, "plan")]


def test_stars_and_reset_card_are_ledgered_and_redeemable(client, auth_headers):
    user_id, org_id, csrf = _register(client)
    at = now_ms()
    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        connection.execute(
            """INSERT INTO mt_quota_balances
            (org_id,unit,period_start_ms,period_end_ms,granted,consumed,soft_limit,hard_limit,
             overage_policy,updated_at_ms)
            VALUES(?,?,?,?,?,?,?,?,?,?)""",
            (org_id, "token", at - 86_400_000, at + 86_400_000, 1000, 200, 800, 1000, "reject", at),
        )
        connection.commit()

    granted = client.post("/api/admin/rewards/grant", headers=auth_headers, json={
        "org_id": org_id, "amount": 25, "reason": "测试补发",
    })
    assert granted.status_code == 200, granted.text
    assert granted.json()["balance"] == 25
    duplicate = client.post("/api/admin/rewards/grant", headers=auth_headers, json={
        "org_id": org_id, "amount": 25, "reason": "测试补发", "source_id": granted.json()["source_id"],
    })
    assert duplicate.status_code == 200
    assert duplicate.json()["duplicate"] is True
    assert duplicate.json()["balance"] == 25

    issued = client.post("/api/admin/rewards/cards", headers=auth_headers, json={
        "org_id": org_id, "count": 1, "reason": "测试发放", "expires_days": 30,
    })
    assert issued.status_code == 200, issued.text
    code = issued.json()["cards"][0]["code"]

    redeemed = client.post(
        f"/api/v1/orgs/{org_id}/reset-cards/redeem", headers=csrf, json={"code": code},
    )
    assert redeemed.status_code == 200, redeemed.text
    assert redeemed.json()["reset"] == [{"unit": "token", "restored": 200}]
    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        # 注册即授试用（bec1cb7f）另有一条当月账期行；本用例的账面是上面
        # 手工插入的 (at-1天, at+1天) 周期行，必须按周期精确定位，不能 fetchone 撞行。
        row = connection.execute(
            "SELECT granted,consumed FROM mt_quota_balances WHERE org_id=? AND unit='token' AND period_start_ms=?",
            (org_id, at - 86_400_000),
        ).fetchone()
        card = connection.execute(
            "SELECT status,redeemed_by FROM mt_reset_cards WHERE org_id=?", (org_id,),
        ).fetchone()
        star = connection.execute(
            "SELECT balance FROM mt_star_balances WHERE org_id=?", (org_id,),
        ).fetchone()
        ledger_net = connection.execute(
            "SELECT COALESCE(SUM(delta),0) FROM mt_quota_ledger WHERE org_id=? AND unit='token'",
            (org_id,),
        ).fetchone()[0]
    # 重置卡把已用额度记入 granted，保留 consumed 历史；可用额度回到 1000。
    assert row["granted"] == 1200
    assert row["consumed"] == 200
    assert row["granted"] - row["consumed"] == 1000
    # token 账本净额 = 注册试用授额 +300_000（append-only，不可删）+ 重置卡 +200。
    assert ledger_net == 300_200
    assert card["status"] == "redeemed"
    assert card["redeemed_by"] == user_id
    assert star["balance"] == 25

    account = client.get(f"/api/v1/orgs/{org_id}/rewards", headers=csrf)
    assert account.status_code == 200, account.text
    assert account.json()["star_balance"] == 25
    assert account.json()["cards"][0]["status"] == "redeemed"


def test_unlock_login_limit_requires_email_and_source_ip(client, auth_headers):
    user_id, _, _ = _register(client, "locked@example.invalid")
    for _ in range(5):
        failed = client.post("/api/v1/auth/login", json={
            "email": "locked@example.invalid", "password": "wrong-password", "device_name": "pytest",
        })
        assert failed.status_code == 401, failed.text
    limited = client.post("/api/v1/auth/login", json={
        "email": "locked@example.invalid", "password": PASSWORD, "device_name": "pytest",
    })
    assert limited.status_code == 429, limited.text

    # 键是 sha256(salt:email:client_ip)，邮箱与 IP 必须同时匹配才找得到记录。
    miss = client.post("/api/admin/billing/login-limits/unlock", headers=auth_headers, json={
        "email": "locked@example.invalid", "client_ip": "203.0.113.9",
    })
    assert miss.status_code == 404
    assert miss.json()["code"] == "LOGIN_LIMIT_NOT_FOUND"

    unlocked = client.post("/api/admin/billing/login-limits/unlock", headers=auth_headers, json={
        "email": "locked@example.invalid", "client_ip": "testclient",
    })
    assert unlocked.status_code == 200, unlocked.text
    assert unlocked.json()["cleared"] == 1
    assert unlocked.json()["failure_count"] == 5
    assert unlocked.json()["was_locked"] is True

    # 解锁后错误口令重新变成 401（而非锁定 429），正确口令可以登录。
    retried = client.post("/api/v1/auth/login", json={
        "email": "locked@example.invalid", "password": "wrong-password", "device_name": "pytest",
    })
    assert retried.status_code == 401
    ok = client.post("/api/v1/auth/login", json={
        "email": "locked@example.invalid", "password": PASSWORD, "device_name": "pytest",
    })
    assert ok.status_code == 200, ok.text
    assert ok.json()["user"]["id"] == user_id
    assert client.post("/api/admin/billing/login-limits/unlock", json={
        "email": "locked@example.invalid", "client_ip": "testclient",
    }).status_code == 401


def test_admin_configures_registration_gift_for_new_signups(client, auth_headers):
    initial = client.get("/api/admin/billing/registration-gift", headers=auth_headers)
    assert initial.status_code == 200, initial.text
    assert initial.json()["days"] == 30 and initial.json()["enabled"] is True

    catalog = client.get("/api/admin/billing/features/catalog", headers=auth_headers).json()
    feature_key = catalog[0]["key"]
    updated = client.put("/api/admin/billing/registration-gift", headers=auth_headers, json={
        "enabled": True, "days": 14, "plan_code": "trial",
        "feature_keys": [feature_key], "reason": "本周注册活动",
    })
    assert updated.status_code == 200, updated.text
    settings = updated.json()["settings"]
    assert settings["days"] == 14 and settings["feature_keys"] == [feature_key]

    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    registered = client.post("/api/v1/auth/register", json={
        "email": "gift-signup@example.invalid", "password": PASSWORD,
        "org_name": "Gift Signup Org", "device_name": "pytest", "agreements": agreements,
    })
    assert registered.status_code == 201, registered.text
    gift = registered.json()["registration_gift"]
    assert gift["days"] == 14 and gift["plan_code"] == "trial"
    assert feature_key in gift["feature_keys"]

    invalid = client.put("/api/admin/billing/registration-gift", headers=auth_headers, json={
        "enabled": True, "days": 0, "plan_code": "trial", "feature_keys": [],
    })
    assert invalid.status_code == 422
    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        audit = connection.execute(
            "SELECT COUNT(*) FROM mt_audit_log WHERE action='billing.registration_gift.update'"
        ).fetchone()[0]
    assert audit == 1, "非法配置不得写审计或落库"


def test_registration_succeeds_without_gift_when_admin_disables_it(client, auth_headers):
    disabled = client.put("/api/admin/billing/registration-gift", headers=auth_headers, json={
        "enabled": False, "days": 30, "plan_code": "trial", "feature_keys": [],
        "reason": "暂停注册赠礼",
    })
    assert disabled.status_code == 200, disabled.text
    assert disabled.json()["settings"]["enabled"] is False

    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    registered = client.post("/api/v1/auth/register", json={
        "email": "gift-off-signup@example.invalid", "password": PASSWORD,
        "org_name": "Gift Off Org", "device_name": "pytest", "agreements": agreements,
    })
    # 关闭赠礼时注册仍必须成功：账号已落库，响应不得在提交后抛异常。
    assert registered.status_code == 201, registered.text
    body = registered.json()
    assert body["registration_gift"] is None
    org_id = body["memberships"][0]["org_id"]

    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        trials_count = connection.execute(
            "SELECT COUNT(*) FROM mt_trials WHERE org_id=?", (org_id,),
        ).fetchone()[0]
        orders_count = connection.execute(
            "SELECT COUNT(*) FROM mt_orders WHERE org_id=?", (org_id,),
        ).fetchone()[0]
        entitlements_count = connection.execute(
            "SELECT COUNT(*) FROM mt_entitlements WHERE org_id=?", (org_id,),
        ).fetchone()[0]
    assert trials_count == 0, "关闭赠礼后不得产生试用行"
    assert orders_count == 0, "关闭赠礼后不得产生 $0 赠礼订单"
    assert entitlements_count == 0, "关闭赠礼后不得产生权益行"


def test_admin_gift_membership_to_existing_user_with_active_trial(client, auth_headers):
    user_id, org_id, _ = _register(client, "gift-me@example.invalid")
    catalog = client.get("/api/admin/billing/features/catalog", headers=auth_headers)
    assert catalog.status_code == 200, catalog.text
    feature_key = catalog.json()[0]["key"]

    response = client.post(f"/api/admin/billing/users/{user_id}/gift", headers=auth_headers, json={
        "plan_code": "cloud_starter", "days": 45, "feature_keys": [feature_key],
        "reason": "新会员活动赠送",
    })
    assert response.status_code == 200, response.text
    body = response.json()
    assert body["org_id"] == org_id
    assert body["trial"]["days"] == 45
    assert body["trial"]["status"] == "active"
    assert body["extra_features"] == [feature_key]

    with closing(connect(client.app.state.settings.database_url)) as connection:
        count = connection.execute(
            "SELECT COUNT(*) FROM mt_trials WHERE org_id=? AND status='active'", (org_id,),
        ).fetchone()[0]
        audit = connection.execute(
            "SELECT COUNT(*) FROM mt_audit_log WHERE action='user.membership.gift' AND object_id=?",
            (user_id,),
        ).fetchone()[0]
    assert count == 2, "注册试用与管理员赠送应是两笔独立、可回收的权益"
    assert audit == 1


def test_admin_gift_rejects_foreign_org_and_unknown_user(client, auth_headers):
    user_id, _, _ = _register(client, "gift-scope@example.invalid")
    other_id, other_org, _ = _register(client, "gift-other@example.invalid")
    foreign = client.post(f"/api/admin/billing/users/{user_id}/gift", headers=auth_headers, json={
        "org_id": other_org, "plan_code": "cloud_starter", "days": 7,
    })
    assert foreign.status_code == 403, foreign.text
    assert foreign.json()["code"] == "ORG_NOT_MEMBER"
    missing = client.post("/api/admin/billing/users/no-such-user/gift", headers=auth_headers, json={
        "plan_code": "cloud_starter", "days": 7,
    })
    assert missing.status_code == 404
    assert missing.json()["code"] == "USER_NOT_FOUND"


def test_admin_marks_email_verified_once(client, auth_headers):
    user_id, _, _ = _register(client, "verify-me@example.invalid")
    verified = client.post(f"/api/admin/billing/users/{user_id}/verify-email", headers=auth_headers)
    assert verified.status_code == 200, verified.text
    assert verified.json()["user"]["email_verified_at_ms"] is not None
    again = client.post(f"/api/admin/billing/users/{user_id}/verify-email", headers=auth_headers)
    assert again.status_code == 409
    assert again.json()["code"] == "EMAIL_ALREADY_VERIFIED"
    missing = client.post("/api/admin/billing/users/no-such-user/verify-email", headers=auth_headers)
    assert missing.status_code == 404
    assert missing.json()["code"] == "USER_NOT_FOUND"


def test_owner_transfer_and_member_removal_keep_one_owner(client, auth_headers):
    owner_id, org_id, _ = _register(client, "owner@example.invalid")
    member_id, _, _ = _register(client, "member@example.invalid")
    added = client.post(f"/api/v1/orgs/{org_id}/members", json={
        "email": "member@example.invalid", "role": "member",
    }, headers={"X-CSRF-Token": _csrf_for(client, "owner@example.invalid")})
    assert added.status_code == 201, added.text

    not_member = client.post(f"/api/admin/billing/orgs/{org_id}/owner", headers=auth_headers, json={
        "user_id": "no-such-member",
    })
    assert not_member.status_code == 404
    assert not_member.json()["code"] == "MEMBER_NOT_FOUND"

    transferred = client.post(f"/api/admin/billing/orgs/{org_id}/owner", headers=auth_headers, json={
        "user_id": member_id,
    })
    assert transferred.status_code == 200, transferred.text
    assert transferred.json()["owner_user_id"] == member_id
    assert transferred.json()["demoted"] == [owner_id]
    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        roles = dict(connection.execute(
            "SELECT user_id,role FROM mt_memberships WHERE org_id=?", (org_id,),
        ).fetchall())
    assert roles == {owner_id: "admin", member_id: "owner"}

    again = client.post(f"/api/admin/billing/orgs/{org_id}/owner", headers=auth_headers, json={
        "user_id": member_id,
    })
    assert again.status_code == 409
    assert again.json()["code"] == "OWNER_ALREADY_SET"

    removed = client.delete(f"/api/admin/billing/orgs/{org_id}/members/{owner_id}", headers=auth_headers)
    assert removed.status_code == 200, removed.text
    last_owner = client.delete(f"/api/admin/billing/orgs/{org_id}/members/{member_id}", headers=auth_headers)
    assert last_owner.status_code == 409
    assert last_owner.json()["code"] == "LAST_OWNER"
    missing = client.delete("/api/admin/billing/orgs/no-such-org/members/x", headers=auth_headers)
    assert missing.status_code == 404
    assert missing.json()["code"] == "ORG_NOT_FOUND"


def _csrf_for(client, email: str) -> str:
    """登录指定用户拿一个可用 CSRF，并把该用户的会话 cookie 留在 TestClient 上。"""
    login = client.post("/api/v1/auth/login", json={
        "email": email, "password": PASSWORD, "device_name": "pytest",
    })
    assert login.status_code == 200, login.text
    return login.json()["csrf_token"]


def test_revoke_single_reset_card_is_idempotent_and_errors(client, auth_headers):
    _, org_id, _ = _register(client, "revoke-card@example.invalid")
    issued = client.post("/api/admin/rewards/cards", headers=auth_headers, json={
        "org_id": org_id, "count": 1, "reason": "撤销用例", "expires_days": 30,
    })
    assert issued.status_code == 200, issued.text
    card_id = issued.json()["cards"][0]["id"]

    revoked = client.post(f"/api/admin/billing/reset-cards/{card_id}/revoke", headers=auth_headers)
    assert revoked.status_code == 200, revoked.text
    assert revoked.json() == {"id": card_id, "status": "revoked"}
    twice = client.post(f"/api/admin/billing/reset-cards/{card_id}/revoke", headers=auth_headers)
    assert twice.status_code == 409
    assert twice.json()["code"] == "RESET_CARD_NOT_USABLE"
    missing = client.post("/api/admin/billing/reset-cards/no-such-card/revoke", headers=auth_headers)
    assert missing.status_code == 404
    assert missing.json()["code"] == "RESET_CARD_NOT_FOUND"


def test_partial_refund_credits_balance_caps_and_closes_order(client, auth_headers):
    _, org_id, _ = _register(client, "partial-refund@example.invalid")
    created = client.post("/api/admin/billing/orders", headers=auth_headers, json={
        "org_id": org_id, "plan_code": "cloud_starter",
    })
    assert created.status_code == 200, created.text
    order_id = created.json()["order"]["id"]
    payable = int(created.json()["order"]["payable_minor"])
    assert payable > 0

    paid = client.post(f"/api/admin/billing/orders/{order_id}/sandbox-pay", headers=auth_headers)
    assert paid.status_code == 200, paid.text

    first = client.post(f"/api/admin/billing/orders/{order_id}/refund-partial", headers=auth_headers, json={
        "amount_minor": 300, "reason": "部分退款",
    })
    assert first.status_code == 200, first.text
    assert first.json()["refunded_minor"] == 300
    assert first.json()["remaining_minor"] == payable - 300
    assert first.json()["fully_refunded"] is False
    assert first.json()["order"]["status"] == "paid"

    # 部分退款后不能再走全额退款（会重复退），必须用部分退款退余量。
    full = client.post(f"/api/admin/billing/orders/{order_id}/refund", headers=auth_headers)
    assert full.status_code == 409
    assert full.json()["code"] == "ORDER_PARTIALLY_REFUNDED"

    over = client.post(f"/api/admin/billing/orders/{order_id}/refund-partial", headers=auth_headers, json={
        "amount_minor": payable,
    })
    assert over.status_code == 409
    assert over.json()["code"] == "REFUND_EXCEEDS_PAYABLE"

    rest = client.post(f"/api/admin/billing/orders/{order_id}/refund-partial", headers=auth_headers, json={
        "amount_minor": payable - 300, "reason": "退剩余",
    })
    assert rest.status_code == 200, rest.text
    assert rest.json()["fully_refunded"] is True
    assert rest.json()["remaining_minor"] == 0
    assert rest.json()["order"]["status"] == "refunded"
    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        balance = connection.execute(
            "SELECT balance_minor FROM mt_accounts WHERE org_id=? AND owner_type='org'", (org_id,),
        ).fetchone()["balance_minor"]
        entitlement = connection.execute(
            "SELECT status FROM mt_entitlements WHERE source_order_id=?", (order_id,),
        ).fetchone()["status"]
        refunds = connection.execute(
            "SELECT COUNT(*) AS n FROM mt_refunds WHERE order_id=?", (order_id,),
        ).fetchone()["n"]
    # 余额收到的正是两次部分退款之和，权益已经回收。
    assert balance == payable
    assert entitlement == "revoked"
    assert refunds == 2

    exhausted = client.post(f"/api/admin/billing/orders/{order_id}/refund-partial", headers=auth_headers, json={
        "amount_minor": 1,
    })
    assert exhausted.status_code == 409
    assert exhausted.json()["code"] == "ORDER_NOT_REFUNDABLE"


def _paid_admin_order(client, auth_headers, email: str, idem: str) -> tuple[str, int, str]:
    _, org_id, _ = _register(client, email)
    created = client.post("/api/admin/billing/orders", headers=auth_headers, json={
        "org_id": org_id, "plan_code": "cloud_starter", "idempotency_key": idem,
    })
    assert created.status_code == 200, created.text
    order_id = created.json()["order"]["id"]
    payable = int(created.json()["order"]["payable_minor"])
    paid = client.post(f"/api/admin/billing/orders/{order_id}/sandbox-pay", headers=auth_headers)
    assert paid.status_code == 200, paid.text
    return order_id, payable, org_id


def test_partial_refund_same_key_is_idempotent(client, auth_headers):
    order_id, payable, org_id = _paid_admin_order(
        client, auth_headers, "refund-idempotent@example.invalid", "refund-idem-order"
    )
    payload = {"amount_minor": 300, "reason": "网络重试", "idempotency_key": "refund-retry-key"}
    first = client.post(f"/api/admin/billing/orders/{order_id}/refund-partial",
                        headers=auth_headers, json=payload)
    assert first.status_code == 200, first.text
    replay = client.post(f"/api/admin/billing/orders/{order_id}/refund-partial",
                         headers=auth_headers, json=payload)
    assert replay.status_code == 200, replay.text
    assert replay.json()["duplicate"] is True
    assert replay.json()["refunded_minor"] == 300

    conflict = client.post(f"/api/admin/billing/orders/{order_id}/refund-partial",
                           headers=auth_headers, json={**payload, "amount_minor": 301})
    assert conflict.status_code == 409
    assert conflict.json()["code"] == "REFUND_IDEMPOTENCY_CONFLICT"

    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        assert connection.execute(
            "SELECT COUNT(*) AS n FROM mt_refunds WHERE order_id=? AND provider_ref=?",
            (order_id, "refund-retry-key"),
        ).fetchone()["n"] == 1
        assert int(connection.execute(
            "SELECT refunded_amount_minor FROM mt_orders WHERE id=?", (order_id,)
        ).fetchone()["refunded_amount_minor"]) == 300
        balance = int(connection.execute(
            "SELECT balance_minor FROM mt_accounts WHERE org_id=? AND owner_type='org'", (org_id,)
        ).fetchone()["balance_minor"])
    assert balance == 300


def test_concurrent_partial_refunds_do_not_overwrite_or_exceed_payable(client, auth_headers):
    order_id, payable, org_id = _paid_admin_order(
        client, auth_headers, "refund-concurrent@example.invalid", "refund-concurrent-order"
    )
    amount = payable // 2 + 1

    def refund(index: int):
        # TestClient 可跨线程发请求；每个请求使用独立数据库连接。
        return client.post(
            f"/api/admin/billing/orders/{order_id}/refund-partial",
            headers=auth_headers,
            json={"amount_minor": amount, "reason": f"并发退款 {index}",
                  "idempotency_key": f"concurrent-refund-{index}"},
        )

    with ThreadPoolExecutor(max_workers=2) as pool:
        responses = list(pool.map(refund, (1, 2)))
    statuses = sorted(response.status_code for response in responses)
    assert statuses == [200, 409], [(r.status_code, r.text) for r in responses]
    rejected = next(response for response in responses if response.status_code == 409)
    assert rejected.json()["code"] in {"REFUND_EXCEEDS_PAYABLE", "REFUND_CONFLICT"}

    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        order = connection.execute(
            "SELECT status,refunded_amount_minor,payable_minor FROM mt_orders WHERE id=?", (order_id,)
        ).fetchone()
        refund_rows = connection.execute(
            "SELECT COUNT(*) AS n,COALESCE(SUM(amount_minor),0) AS total "
            "FROM mt_refunds WHERE order_id=? AND channel='balance'", (order_id,),
        ).fetchone()
        balance = int(connection.execute(
            "SELECT balance_minor FROM mt_accounts WHERE org_id=? AND owner_type='org'", (org_id,)
        ).fetchone()["balance_minor"])
    assert int(order["refunded_amount_minor"]) == amount
    assert int(order["refunded_amount_minor"]) <= int(order["payable_minor"])
    assert refund_rows["n"] == 1
    assert int(refund_rows["total"]) == amount
    assert balance == amount


def test_partial_refund_same_external_key_on_two_orders_credits_both(client, auth_headers):
    first_id, _, first_org = _paid_admin_order(
        client, auth_headers, "refund-shared-key-1@example.invalid", "refund-shared-order-1"
    )
    second_id, _, second_org = _paid_admin_order(
        client, auth_headers, "refund-shared-key-2@example.invalid", "refund-shared-order-2"
    )
    assert first_org != second_org
    payload = {"amount_minor": 100, "reason": "跨订单同幂等键", "idempotency_key": "shared-refund-key"}
    for order_id in (first_id, second_id):
        response = client.post(
            f"/api/admin/billing/orders/{order_id}/refund-partial",
            headers=auth_headers, json=payload,
        )
        assert response.status_code == 200, response.text
        assert response.json()["duplicate"] is False

    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        for order_id, org_id in ((first_id, first_org), (second_id, second_org)):
            assert connection.execute(
                "SELECT COUNT(*) AS n FROM mt_refunds WHERE order_id=? AND provider_ref=?",
                (order_id, "shared-refund-key"),
            ).fetchone()["n"] == 1
            assert connection.execute(
                "SELECT balance_minor FROM mt_accounts WHERE org_id=? AND owner_type='org'",
                (org_id,),
            ).fetchone()["balance_minor"] == 100
        assert connection.execute(
            "SELECT COUNT(DISTINCT source_id) AS n FROM mt_ledger_entries "
            "WHERE source_type='order_partial_refund' AND source_id IN (?,?)",
            (first_id, second_id),
        ).fetchone()["n"] == 2


def test_partial_refund_mysql_uses_row_lock_and_conditional_update(client, auth_headers, monkeypatch):
    """不依赖真实 MySQL：记录方言分支 SQL，SQLite 执行时仅去掉 FOR UPDATE。"""
    order_id, _, _ = _paid_admin_order(
        client, auth_headers, "refund-mysql-shape@example.invalid", "refund-mysql-shape-order"
    )
    real_database = Database(os.environ["DATABASE_URL"], busy_timeout_ms=30_000)
    statements: list[str] = []

    class MySQLShapeConnection:
        dialect = "mysql"

        def __init__(self, raw):
            self.raw = raw

        def execute(self, sql, params=()):
            statements.append(" ".join(sql.split()).upper())
            executable = sql.replace(" FOR UPDATE", "") if sql.endswith(" FOR UPDATE") else sql
            return self.raw.execute(executable, params)

        def __getattr__(self, name):
            return getattr(self.raw, name)

    class MySQLShapeDatabase:
        def transaction(self):
            inner = real_database.transaction()

            class Transaction:
                def __enter__(self):
                    return MySQLShapeConnection(inner.__enter__())

                def __exit__(self, exc_type, exc, tb):
                    return inner.__exit__(exc_type, exc, tb)

            return Transaction()

    monkeypatch.setattr(admin_api, "database", lambda request: MySQLShapeDatabase())
    response = client.post(f"/api/admin/billing/orders/{order_id}/refund-partial",
                           headers=auth_headers, json={"amount_minor": 100, "reason": "SQL 形状验证"})
    assert response.status_code == 200, response.text
    lock_sql = next(sql for sql in statements if sql.startswith("SELECT * FROM MT_ORDERS WHERE ID="))
    assert lock_sql.endswith("FOR UPDATE")
    update_sql = next(sql for sql in statements if sql.startswith("UPDATE MT_ORDERS SET REFUNDED_AMOUNT_MINOR="))
    assert "REFUNDED_AMOUNT_MINOR=?" in update_sql
    assert "REFUNDED_AMOUNT_MINOR+?<=PAYABLE_MINOR" in update_sql
