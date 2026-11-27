from __future__ import annotations

import asyncio
import json
from typing import Any

from app.gateway import api as gateway_api
from app.gateway import metering, store
from app.gateway.channel import build_channel
from app.gateway.pricing import amount_micros, estimate_prompt_tokens

ORG_ID = "org_gateway_test"
PUBLIC_MODEL = "marguerite-m-lite"
PRICE = {"currency": "CNY", "input_micros_per_mtok": 100_000_000,
         "output_micros_per_mtok": 200_000_000, "cached_input_micros_per_mtok": 20_000_000}
# 零售价以公开目录为准：目录里 marguerite-m-lite 为 1 / 2.4 元每百万 token。
CATALOG_PRICE = {"currency": "CNY", "input_micros_per_mtok": 1_000_000,
                 "output_micros_per_mtok": 2_400_000, "cached_input_micros_per_mtok": 0}


def snapshot(database, org_id: str) -> dict[str, Any]:
    with database.transaction() as connection:
        tables: dict[str, Any] = {}
        for name in ("gw_channels", "gw_api_keys", "gw_requests", "gw_usage", "gw_reservations"):
            tables[name] = [dict(row) for row in connection.execute(f"SELECT * FROM {name}").fetchall()]
        tables["mt_quota_balances"] = [dict(row) for row in connection.execute(
            "SELECT * FROM mt_quota_balances WHERE org_id=?", (org_id,)).fetchall()]
        tables["mt_quota_ledger"] = [dict(row) for row in connection.execute(
            "SELECT * FROM mt_quota_ledger WHERE org_id=? ORDER BY created_at_ms", (org_id,)).fetchall()]
        tables["mt_accounts"] = [dict(row) for row in connection.execute(
            "SELECT * FROM mt_accounts WHERE org_id=?", (org_id,)).fetchall()]
        tables["mt_ledger_entries"] = [dict(row) for row in connection.execute(
            "SELECT * FROM mt_ledger_entries WHERE org_id=? ORDER BY created_at_ms", (org_id,)).fetchall()]
        tables["gw_audit"] = [dict(row) for row in connection.execute(
            "SELECT * FROM gw_audit ORDER BY created_at_ms").fetchall()]
        return tables


def _chat_body(stream: bool = False, max_tokens: int = 64) -> dict:
    return {
        "model": PUBLIC_MODEL,
        "messages": [{"role": "user", "content": "你好"}],
        "max_tokens": max_tokens,
        "stream": stream,
    }


def _auth(key: dict) -> dict[str, str]:
    return {"Authorization": f"Bearer {key['plaintext']}"}


def test_models_exposes_brand_identity_only(self_hosted_channel, gateway_key, client):
    """对外目录只给品牌身份；上游 provider / model / source_type 不出现在公开响应里。"""
    response = client.get("/v1/models", headers=_auth(gateway_key))
    assert response.status_code == 200, response.text
    items = response.json()["data"]
    assert items and items[0]["id"] == PUBLIC_MODEL
    item = items[0]
    assert item["owned_by"] == "marguerite"
    published = {row["id"]: row for row in client.get("/api/store/catalog").json()["models"]}
    assert item["version"] == published[PUBLIC_MODEL]["version"]
    assert item["available"] is True
    for leaked in ("upstream", "provider", "source_type"):
        assert leaked not in item, f"对外模型卡片泄露了 {leaked}"
    assert item["capabilities"]
    assert item["pricing"]["currency"] == "CNY"


def test_models_can_disclose_upstream_for_ops(self_hosted_channel, gateway_key, client, monkeypatch):
    """上游真名只进审计，不进响应头：运维在 gw_requests 里排障，客户端拿不到。

    2026-11 起响应头只保留 Marguerite 身份；此前靠 MGW_EXPOSE_UPSTREAM 开一个
    全局响应头等于给所有调用方发上游清单，已移除。
    """
    monkeypatch.setenv("MGW_EXPOSE_UPSTREAM", "1")
    response = client.post("/v1/chat/completions", json=_chat_body(), headers=_auth(gateway_key))
    assert response.status_code == 200, response.text
    assert "X-Marguerite-Upstream-Model" not in response.headers
    request_id = response.headers["X-Marguerite-Request-Id"]
    from app.db import connect

    with connect(client.app.state.settings.database_url) as connection:
        row = connection.execute(
            "SELECT upstream_model FROM gw_requests WHERE request_id=?", (request_id,)
        ).fetchone()
    assert row is not None and row["upstream_model"] == "stub-chat-1"


def test_non_stream_reserve_settle_refund_and_reconcile(
    client, funded, self_hosted_channel, gateway_key, auth_headers
):
    database = funded["database"]
    before = snapshot(database, ORG_ID)

    response = client.post("/v1/chat/completions", json=_chat_body(), headers=_auth(gateway_key))
    assert response.status_code == 200, response.text
    body = response.json()
    # 对外回执只呈现目录身份；真实上游仍完整落在 gw_usage 审计里。
    assert body["model"] == PUBLIC_MODEL
    assert response.headers["X-Marguerite-Model"] == PUBLIC_MODEL
    assert response.headers["X-Marguerite-Model-Version"] == "2026.11"
    assert "X-Marguerite-Upstream-Provider" not in response.headers
    assert response.headers["X-Marguerite-Usage-Source"] == "upstream"

    request_id = response.headers["X-Marguerite-Request-Id"]
    after = snapshot(database, ORG_ID)

    reservation = next(row for row in after["gw_reservations"] if row["request_id"] == request_id)
    assert reservation["state"] == "refunded"
    assert reservation["settled_tokens"] == 19
    assert reservation["reserved_tokens"] > reservation["settled_tokens"]
    assert reservation["refunded_tokens"] == reservation["reserved_tokens"] - reservation["settled_tokens"]

    expected_micros = amount_micros(prompt_tokens=12, cached_tokens=0, completion_tokens=7, price=CATALOG_PRICE)
    assert expected_micros == 29
    usage = next(row for row in after["gw_usage"] if row["request_id"] == request_id)
    assert usage["amount_micros"] == expected_micros
    assert usage["usage_source"] == "upstream"
    assert usage["upstream_model"] == "stub-chat-1"
    assert usage["source_type"] == "self_hosted"

    request = next(row for row in after["gw_requests"] if row["request_id"] == request_id)
    assert request["status"] == "succeeded"
    assert request["http_status"] == 200

    # 套餐 token：额度 1,000,000，消耗 19
    quota = after["mt_quota_balances"][0]
    assert quota["consumed"] == 19
    assert before["mt_quota_balances"][0]["consumed"] == 0

    # 套餐额度覆盖全部 19 token，钱包不应再扣钱
    account = after["mt_accounts"][0]
    assert account["balance_minor"] == 100000

    with database.transaction() as connection:
        reconcile = store.reconcile(connection, ORG_ID)
    assert reconcile["usage_micros"] == expected_micros
    assert reconcile["quota_tokens"] == 19
    assert reconcile["expected_minor"] == 0
    assert reconcile["net_charged_minor"] == 0
    assert reconcile["delta_minor"] == 0

    billing = client.get("/api/admin/billing/reconcile", headers=auth_headers)
    assert billing.status_code == 200, billing.text
    assert billing.json()["quota_issues"] == []

    # 供人工核对的证据
    print("\n[before-quota]", json.dumps(before["mt_quota_balances"], ensure_ascii=False))
    print("[after-quota]", json.dumps(after["mt_quota_balances"], ensure_ascii=False))
    print("[after-account]", json.dumps(after["mt_accounts"], ensure_ascii=False))
    print("[after-wallet-ledger]", json.dumps(after["mt_ledger_entries"], ensure_ascii=False))
    print("[after-reservation]", json.dumps(reservation, ensure_ascii=False))
    print("[after-usage]", json.dumps(usage, ensure_ascii=False))
    print("[after-request]", json.dumps(request, ensure_ascii=False))


def test_streaming_settles_from_upstream_usage(client, funded, self_hosted_channel, gateway_key):
    with client.stream("POST", "/v1/chat/completions", json=_chat_body(stream=True), headers=_auth(gateway_key)) as response:
        assert response.status_code == 200
        assert response.headers["content-type"].startswith("text/event-stream")
        request_id = response.headers["X-Marguerite-Request-Id"]
        text = "".join(response.iter_text())
    assert "data: [DONE]" in text
    chunks = [json.loads(line[6:]) for line in text.splitlines() if line.startswith("data: ") and line[6:] != "[DONE]"]
    content = "".join(
        (choice.get("delta") or {}).get("content") or ""
        for chunk in chunks for choice in (chunk.get("choices") or [])
    )
    assert content == "你好"

    with funded["database"].transaction() as connection:
        usage = store.usage_for_request(connection, request_id)
        reservation = store.reservation_for(connection, request_id)
        request = store.request_for(connection, request_id)
    assert usage is not None and usage["total_tokens"] == 19
    assert usage["usage_source"] == "upstream"
    assert reservation["state"] == "refunded"
    assert reservation["settled_tokens"] == 19
    assert request["status"] == "succeeded"


def test_streaming_client_abort_refunds_unused(client, funded, self_hosted_channel, gateway_key):
    database = funded["database"]
    request_id = "req_abort_manual"
    with database.transaction() as connection:
        row = store.get_channel(connection, self_hosted_channel["id"])
        channel = build_channel(store.channel_config(row))
        model = store.channel_config(row).model(PUBLIC_MODEL)
        key_row = connection.execute(
            "SELECT * FROM gw_api_keys WHERE prefix=?", (gateway_key["info"]["prefix"],)
        ).fetchone()
        store.create_request(
            connection, request_id=request_id, org_id=ORG_ID, key_id=key_row["id"],
            channel_id=row["id"], idempotency_key=None, public_model=PUBLIC_MODEL,
            upstream_provider="stub", upstream_model="stub-chat-1", upstream_version="2026-11",
            source_type="self_hosted", stream=True,
        )
        metering.reserve(
            connection, request_id=request_id, org_id=ORG_ID, key_id=key_row["id"],
            tokens=500, micros=100_000,
        )

    async def scenario():
        generator = gateway_api._stream_turn(
            database=database, request_id=request_id, channel=channel, model=model,
            payload=_chat_body(stream=True, max_tokens=128),
            upstream_headers={"x-request-id": request_id}, key=dict(key_row),
            prompt_estimate=estimate_prompt_tokens(_chat_body()["messages"]),
        )
        first = await anext(generator)
        assert b"data:" in first
        await generator.aclose()

    asyncio.run(scenario())

    with database.transaction() as connection:
        reservation = store.reservation_for(connection, request_id)
        usage = store.usage_for_request(connection, request_id)
        request = store.request_for(connection, request_id)
    assert reservation["state"] == "refunded"
    assert 0 < reservation["settled_tokens"] < 500
    assert reservation["refunded_tokens"] == 500 - reservation["settled_tokens"]
    assert usage is not None and usage["total_tokens"] == reservation["settled_tokens"]
    assert request["status"] == "client_aborted"


def test_upstream_model_mismatch_rejected_and_refunded(
    client, funded, self_hosted_channel, gateway_key, stub_control
):
    stub_control.state.return_model = "impostor-model"
    try:
        response = client.post("/v1/chat/completions", json=_chat_body(), headers=_auth(gateway_key))
    finally:
        stub_control.state.return_model = None
    assert response.status_code == 502, response.text
    assert response.json()["error"]["code"] == "UPSTREAM_MODEL_MISMATCH"

    with funded["database"].transaction() as connection:
        requests = connection.execute("SELECT * FROM gw_requests ORDER BY started_at_ms DESC LIMIT 1").fetchone()
        reservation = store.reservation_for(connection, requests["request_id"])
        usage = store.usage_for_request(connection, requests["request_id"])
        account = connection.execute("SELECT * FROM mt_accounts WHERE org_id=?", (ORG_ID,)).fetchone()
    assert requests["status"] == "failed"
    assert requests["error_code"] == "UPSTREAM_MODEL_MISMATCH"
    assert reservation["state"] == "refunded"
    assert reservation["settled_tokens"] == 0
    assert usage is None
    assert account["balance_minor"] == 100000


def test_idempotency_key_does_not_double_charge(client, funded, self_hosted_channel, gateway_key):
    headers = {**_auth(gateway_key), "Idempotency-Key": "same-request-1"}
    first = client.post("/v1/chat/completions", json=_chat_body(), headers=headers)
    second = client.post("/v1/chat/completions", json=_chat_body(), headers=headers)
    assert first.status_code == 200
    assert second.status_code == 409
    assert second.json()["error"]["code"] == "DUPLICATE_REQUEST"

    with funded["database"].transaction() as connection:
        count = connection.execute("SELECT COUNT(*) AS n FROM gw_usage WHERE org_id=?", (ORG_ID,)).fetchone()["n"]
        account = connection.execute("SELECT * FROM mt_accounts WHERE org_id=?", (ORG_ID,)).fetchone()
    assert count == 1
    assert account["balance_minor"] == 100000


def test_metering_settle_and_refund_are_idempotent(client, funded, auth_headers):
    database = funded["database"]
    request_id = "req_meter_idem"
    with database.transaction() as connection:
        metering.reserve(connection, request_id=request_id, org_id=ORG_ID, key_id="key_x",
                         tokens=100, micros=10_000)
        first = metering.settle(connection, request_id=request_id, tokens=50, micros=5_000)
        second = metering.settle(connection, request_id=request_id, tokens=50, micros=5_000)
        assert first["duplicate"] is False and second["duplicate"] is True
        account_after_charge = connection.execute(
            "SELECT * FROM mt_accounts WHERE org_id=?", (ORG_ID,)).fetchone()
        assert account_after_charge["balance_minor"] == 100000

        refunded = metering.refund(connection, request_id=request_id, reverse_tokens=50, reverse_micros=10_000)
        again = metering.refund(connection, request_id=request_id, reverse_tokens=50, reverse_micros=10_000)
        assert refunded["duplicate"] is False and again["duplicate"] is True
        account_after_refund = connection.execute(
            "SELECT * FROM mt_accounts WHERE org_id=?", (ORG_ID,)).fetchone()
        quota = connection.execute(
            "SELECT * FROM mt_quota_balances WHERE org_id=?", (ORG_ID,)).fetchone()
    assert account_after_refund["balance_minor"] == 100000
    assert quota["consumed"] == 0
    assert refunded["refunded_minor"] == 0
    billing = client.get("/api/admin/billing/reconcile", headers=auth_headers)
    assert billing.status_code == 200
    assert billing.json()["quota_issues"] == []


def test_byok_channel_requires_terminal_user_key(client, funded, stub_upstream, auth_headers):
    payload = {
        "name": "用户自带密钥",
        "kind": "openai_byok",
        "provider": "openai",
        "base_url": stub_upstream,
        "credential_kind": "none",
        "models": [{
            "public_id": "marguerite-m-lite",
            "upstream_model": "stub-chat-1",
            "version": "2026-11",
            "capabilities": {"stream": True, "tools": True, "vision": False,
                             "context_window": 32768, "max_output": 4096},
            "price": {"currency": "CNY", "input_micros_per_mtok": 0,
                      "output_micros_per_mtok": 0, "cached_input_micros_per_mtok": 0},
        }],
    }
    created = client.post("/api/gateway/admin/channels", json=payload, headers=auth_headers)
    assert created.status_code == 200, created.text

    key_response = client.post(
        "/api/gateway/admin/keys",
        json={"org_id": ORG_ID, "name": "byok", "allowed_models": ["marguerite-m-lite"]},
        headers=auth_headers,
    )
    assert key_response.status_code == 200
    plaintext = key_response.json()["key"]
    headers = {"Authorization": f"Bearer {plaintext}"}

    missing = client.post("/v1/chat/completions", json={
        "model": "marguerite-m-lite", "messages": [{"role": "user", "content": "hi"}],
    }, headers=headers)
    assert missing.status_code == 401
    assert missing.json()["error"]["code"] == "UPSTREAM_KEY_REQUIRED"

    supplied = client.post("/v1/chat/completions", json={
        "model": "marguerite-m-lite", "messages": [{"role": "user", "content": "hi"}],
        "max_tokens": 32,
    }, headers={**headers, "X-Marguerite-Upstream-Key": "user-owned-key"})
    assert supplied.status_code == 200, supplied.text

    with funded["database"].transaction() as connection:
        row = connection.execute("SELECT * FROM gw_channels WHERE id=?", (created.json()["id"],)).fetchone()
    assert row["credential_secret"] == ""
    assert row["credential_kind"] == "none"


def test_licensed_channel_requires_authorization_reference(client, funded, auth_headers, stub_upstream, monkeypatch):
    monkeypatch.setenv("STUB_UPSTREAM_KEY", "licensed-key")
    base = {
        "name": "授权渠道",
        "kind": "openai_licensed",
        "provider": "openai",
        "base_url": stub_upstream,
        "credential_kind": "env",
        "credential_ref": "STUB_UPSTREAM_KEY",
        "models": [{
            "public_id": "marguerite-licensed-chat",
            "upstream_model": "stub-chat-1",
            "version": "2026-11",
            "capabilities": {"stream": True, "tools": True, "vision": False,
                             "context_window": 32768, "max_output": 4096},
            "price": {"currency": "CNY", "input_micros_per_mtok": 1_000_000,
                      "output_micros_per_mtok": 2_000_000, "cached_input_micros_per_mtok": 0},
        }],
    }
    rejected = client.post("/api/gateway/admin/channels", json=base, headers=auth_headers)
    assert rejected.status_code == 422
    assert rejected.json()["code"] == "AUTHORIZATION_REF_REQUIRED"

    accepted = client.post("/api/gateway/admin/channels",
                           json={**base, "authorization_ref": "CN-2026-0001"}, headers=auth_headers)
    assert accepted.status_code == 200, accepted.text
    assert accepted.json()["source_type"] == "licensed"
    assert accepted.json()["authorization_ref"] == "CN-2026-0001"


def test_channel_secret_is_sealed_and_never_returned(client, funded, stub_upstream, auth_headers, monkeypatch):
    monkeypatch.setenv("GW_SECRET_KEY", "unit-test-secret-key-32-bytes-long")
    payload = {
        "name": "vault 渠道",
        "kind": "openai_self_hosted",
        "provider": "qwen",
        "base_url": stub_upstream,
        "credential_kind": "vault",
        "credential_secret": "super-secret-value",
        "models": [{
            "public_id": "marguerite-vault-chat",
            "upstream_model": "stub-chat-1",
            "version": "2026-11",
            "capabilities": {"stream": True, "tools": True, "vision": False,
                             "context_window": 32768, "max_output": 4096},
            "price": {"currency": "CNY", "input_micros_per_mtok": 0,
                      "output_micros_per_mtok": 0, "cached_input_micros_per_mtok": 0},
        }],
    }
    created = client.post("/api/gateway/admin/channels", json=payload, headers=auth_headers)
    assert created.status_code == 200, created.text
    assert "super-secret-value" not in created.text
    assert created.json()["has_secret"] is True

    listed = client.get("/api/gateway/admin/channels", headers=auth_headers)
    assert "super-secret-value" not in listed.text

    with funded["database"].transaction() as connection:
        row = connection.execute("SELECT * FROM gw_channels WHERE id=?", (created.json()["id"],)).fetchone()
    assert row["credential_secret"] and "super-secret-value" not in row["credential_secret"]


def test_audit_log_records_control_plane_actions(client, funded, self_hosted_channel, gateway_key, auth_headers):
    audit = client.get("/api/gateway/admin/audit", headers=auth_headers)
    assert audit.status_code == 200
    actions = {item["action"] for item in audit.json()["data"]}
    assert {"channel.create", "key.issue", "quota.topup"}.issubset(actions)
