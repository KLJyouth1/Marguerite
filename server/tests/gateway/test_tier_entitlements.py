from __future__ import annotations

import asyncio
import json

import httpx

from app.multitenant.util import now_ms

ORG = "org_gateway_test"
OTHER_ORG = "org_tier_other"
FREE_ORG = "org_tier_free"
USER = "usr_gateway_test"


def _channel_payload(stub_url: str, public_id: str, org_id: str | None = None) -> dict:
    payload = {
        "name": f"tier-{public_id}",
        "kind": "openai_self_hosted",
        "provider": "stub",
        "base_url": stub_url,
        "credential_kind": "env",
        "credential_ref": "STUB_UPSTREAM_KEY",
        "models": [{
            "public_id": public_id,
            "upstream_model": "stub-chat-1",
            "version": "2026-11",
            "capabilities": {"stream": True, "tools": True, "vision": False,
                             "context_window": 32768, "max_output": 4096},
            "price": {"currency": "CNY", "input_micros_per_mtok": 100_000_000,
                      "output_micros_per_mtok": 200_000_000,
                      "cached_input_micros_per_mtok": 20_000_000},
        }],
        "priority": 100,
        "weight": 1,
    }
    if org_id:
        payload["org_id"] = org_id
    return payload


def _create_channel(client, headers, stub_url: str, public_id: str, org_id: str | None = None):
    response = client.post(
        "/api/gateway/admin/channels",
        json=_channel_payload(stub_url, public_id, org_id),
        headers=headers,
    )
    assert response.status_code == 200, response.text
    return response.json()


def _chat(client, key: str, model: str):
    return client.post(
        "/v1/chat/completions",
        headers={"Authorization": f"Bearer {key}"},
        json={"model": model, "messages": [{"role": "user", "content": "hi"}]},
    )


def _add_org(database, org_id: str) -> None:
    at = now_ms()
    with database.transaction() as connection:
        connection.execute(
            "INSERT OR IGNORE INTO mt_users(id,email,password_hash,status,created_at_ms,updated_at_ms) VALUES(?,?,?,?,?,?)",
            (f"usr_{org_id}", f"{org_id}@example.invalid", "x", "active", at, at),
        )
        connection.execute(
            "INSERT OR IGNORE INTO mt_orgs(id,name,status,created_at_ms,updated_at_ms) VALUES(?,?,?,?,?)",
            (org_id, org_id, "active", at, at),
        )
        connection.execute(
            "INSERT OR IGNORE INTO mt_memberships(org_id,user_id,role,created_at_ms) VALUES(?,?,?,?)",
            (org_id, f"usr_{org_id}", "owner", at),
        )


def _set_plan(database, org_id: str, plan_code: str) -> None:
    with database.transaction() as connection:
        connection.execute(
            "UPDATE mt_entitlements SET plan_code=?, plan_version=1 WHERE org_id=?",
            (plan_code, org_id),
        )


def test_low_tier_model_rejected_then_upgraded(client, auth_headers, gateway_seed,
                                               gateway_key, stub_upstream):
    _create_channel(client, auth_headers, stub_upstream, "marguerite-reasoning-pro")

    denied = _chat(client, gateway_key["plaintext"], "marguerite-reasoning-pro")
    assert denied.status_code == 403, denied.text
    assert denied.json()["error"]["code"] == "TIER_MODEL_NOT_ALLOWED"

    before = client.get(f"/api/admin/billing/orgs/{ORG}/tier", headers=auth_headers).json()
    assert before["id"] == "personal_commercial"
    assert before["rpm"] == 60
    assert before["max_concurrency"] == 2
    assert before["allowed_models"] == ["marguerite-m-lite"]
    assert before["asset_visibility"] == ["public", "private"]
    assert before["channel_scope"] == "shared"
    assert before["wallet_mode"] == "payg"
    assert before["key_limit"] == 1

    # 目录默认只发 m-lite；这里显式给 Pro 加一条测试通道的模型，验证升档门禁本身。
    with gateway_seed["database"].transaction() as connection:
        connection.execute(
            "UPDATE license_tiers SET allowed_models_json=? WHERE id='professional'",
            (json.dumps(["marguerite-m-lite", "marguerite-reasoning-pro"]),),
        )
    _set_plan(gateway_seed["database"], ORG, "cloud_pro")
    allowed = _chat(client, gateway_key["plaintext"], "marguerite-reasoning-pro")
    assert allowed.status_code == 200, allowed.text

    after = client.get(f"/api/admin/billing/orgs/{ORG}/tier", headers=auth_headers).json()
    assert after["id"] == "professional"
    assert after["rpm"] == 120
    assert after["max_concurrency"] == 4
    assert "marguerite-reasoning-pro" in after["allowed_models"]


def test_rpm_key_limit_and_free_tier_are_enforced(client, auth_headers, gateway_seed):
    too_fast = client.post(
        "/api/gateway/admin/keys",
        json={"org_id": ORG, "name": "too-fast", "rpm": 120},
        headers=auth_headers,
    )
    assert too_fast.status_code == 403, too_fast.text
    assert too_fast.json()["code"] == "TIER_RPM_EXCEEDED"

    first = client.post(
        "/api/gateway/admin/keys",
        json={"org_id": ORG, "name": "within-tier", "rpm": 60},
        headers=auth_headers,
    )
    assert first.status_code == 200, first.text
    assert first.json()["key_info"]["rpm"] == 60

    second = client.post(
        "/api/gateway/admin/keys",
        json={"org_id": ORG, "name": "over-key-limit", "rpm": 60},
        headers=auth_headers,
    )
    assert second.status_code == 403, second.text
    assert second.json()["code"] == "TIER_KEY_LIMIT"

    _add_org(gateway_seed["database"], FREE_ORG)
    free_key = client.post(
        "/api/gateway/admin/keys",
        json={"org_id": FREE_ORG, "name": "free", "rpm": 0},
        headers=auth_headers,
    )
    assert free_key.status_code == 403, free_key.text
    assert free_key.json()["code"] == "TIER_GATEWAY_NOT_ALLOWED"


def test_channel_ownership_and_dedicated_tier(client, auth_headers, gateway_seed,
                                              gateway_key, stub_upstream):
    _add_org(gateway_seed["database"], OTHER_ORG)
    _create_channel(client, auth_headers, stub_upstream, "marguerite-m-lite", OTHER_ORG)

    forbidden = _chat(client, gateway_key["plaintext"], "marguerite-m-lite")
    assert forbidden.status_code == 403, forbidden.text
    assert forbidden.json()["error"]["code"] == "TIER_CHANNEL_FORBIDDEN"

    # 平台共享渠道可用，低档共享范围放行。
    _create_channel(client, auth_headers, stub_upstream, "marguerite-m-lite")
    shared_ok = _chat(client, gateway_key["plaintext"], "marguerite-m-lite")
    assert shared_ok.status_code == 200, shared_ok.text

    # 企业档要求专属渠道：只有平台渠道时应明确拒绝，而不是静默降级。
    _set_plan(gateway_seed["database"], ORG, "cloud_enterprise")
    missing = _chat(client, gateway_key["plaintext"], "marguerite-m-lite")
    assert missing.status_code == 403, missing.text
    assert missing.json()["error"]["code"] == "TIER_CHANNEL_REQUIRED"

    _create_channel(client, auth_headers, stub_upstream, "marguerite-m-lite", ORG)
    dedicated_ok = _chat(client, gateway_key["plaintext"], "marguerite-m-lite")
    assert dedicated_ok.status_code == 200, dedicated_ok.text


def test_active_trial_is_not_downgraded_to_free(client, auth_headers, gateway_seed):
    _add_org(gateway_seed["database"], FREE_ORG)
    granted = client.post(
        "/api/admin/billing/trials",
        json={"org_id": FREE_ORG, "plan_code": "cloud_starter", "days": 7},
        headers=auth_headers,
    )
    assert granted.status_code == 200, granted.text

    readback = client.get(f"/api/admin/billing/orgs/{FREE_ORG}/tier", headers=auth_headers).json()
    assert readback["source"] == "trial"
    assert readback["id"] == "personal_commercial"
    assert readback["rpm"] == 30

    too_fast = client.post(
        "/api/gateway/admin/keys",
        json={"org_id": FREE_ORG, "name": "trial-too-fast", "rpm": 60},
        headers=auth_headers,
    )
    assert too_fast.status_code == 403, too_fast.text
    assert too_fast.json()["code"] == "TIER_RPM_EXCEEDED"

    issued = client.post(
        "/api/gateway/admin/keys",
        json={"org_id": FREE_ORG, "name": "trial", "rpm": 30},
        headers=auth_headers,
    )
    assert issued.status_code == 200, issued.text
    assert issued.json()["key_info"]["rpm"] == 30


def test_concurrency_limit_returns_explicit_code(client, auth_headers, gateway_seed,
                                                gateway_key, stub_upstream, stub_control):
    _create_channel(client, auth_headers, stub_upstream, "marguerite-m-lite")
    stub_control.state.delay_s = 0.8

    async def fire():
        transport = httpx.ASGITransport(app=client.app)
        async with httpx.AsyncClient(transport=transport, base_url="http://testserver", timeout=30) as async_client:
            return await asyncio.gather(*[
                async_client.post(
                    "/v1/chat/completions",
                    headers={"Authorization": f"Bearer {gateway_key['plaintext']}"},
                    json={"model": "marguerite-m-lite", "messages": [{"role": "user", "content": "hi"}]},
                )
                for _ in range(3)
            ])

    try:
        responses = asyncio.run(fire())
    finally:
        stub_control.state.delay_s = 0.0

    statuses = sorted(response.status_code for response in responses)
    assert statuses == [200, 200, 429], [response.text for response in responses]
    limited = next(response for response in responses if response.status_code == 429)
    assert limited.json()["error"]["code"] == "TIER_CONCURRENCY_LIMITED"
