from __future__ import annotations

import asyncio
import json
import threading
import time
from pathlib import Path
from typing import Any

import pytest
import uvicorn
from fastapi import FastAPI, Request
from fastapi.responses import JSONResponse, StreamingResponse

from app.gateway import metering, store
from app.gateway.pricing import amount_micros
from app.multitenant.util import now_ms

ORG_ID = "org_gateway_test"
USER_ID = "usr_gateway_test"
UPSTREAM_KEY = "stub-upstream-key"

stub_app = FastAPI()


@stub_app.get("/v1/models")
def stub_models():
    return {"object": "list", "data": [{"id": "stub-chat-1", "object": "model"}]}


@stub_app.post("/v1/chat/completions")
async def stub_chat(request: Request):
    body = await request.json()
    delay = getattr(stub_app.state, "delay_s", 0.0)
    if delay:
        await asyncio.sleep(delay)
    model = getattr(stub_app.state, "return_model", None) or body.get("model", "stub-chat-1")
    usage = {"prompt_tokens": 12, "completion_tokens": 7, "total_tokens": 19}
    if not body.get("stream"):
        return {
            "id": "chatcmpl-stub",
            "object": "chat.completion",
            "created": int(time.time()),
            "model": model,
            "choices": [{
                "index": 0,
                "message": {"role": "assistant", "content": "你好，这是本地桩上游。"},
                "finish_reason": "stop",
            }],
            "usage": usage,
        }

    async def generate():
        yield f'data: {json.dumps({"id": "chatcmpl-stub", "object": "chat.completion.chunk", "model": model, "choices": [{"index": 0, "delta": {"role": "assistant", "content": "你"}}]}, ensure_ascii=False)}\n\n'
        yield f'data: {json.dumps({"id": "chatcmpl-stub", "object": "chat.completion.chunk", "model": model, "choices": [{"index": 0, "delta": {"content": "好"}}]}, ensure_ascii=False)}\n\n'
        yield f'data: {json.dumps({"id": "chatcmpl-stub", "object": "chat.completion.chunk", "model": model, "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}]}, ensure_ascii=False)}\n\n'
        yield f'data: {json.dumps({"id": "chatcmpl-stub", "object": "chat.completion.chunk", "model": model, "choices": [], "usage": usage}, ensure_ascii=False)}\n\n'
        yield "data: [DONE]\n\n"

    return StreamingResponse(generate(), media_type="text/event-stream")


@pytest.fixture
def stub_upstream():
    config = uvicorn.Config(stub_app, host="127.0.0.1", port=0, log_level="error", lifespan="off")
    server = uvicorn.Server(config)
    thread = threading.Thread(target=server.run, daemon=True)
    thread.start()
    deadline = time.time() + 10
    while not server.started and time.time() < deadline:
        time.sleep(0.02)
    if not server.started:
        raise RuntimeError("桩上游启动失败")
    port = server.servers[0].sockets[0].getsockname()[1]
    stub_app.state.return_model = None
    try:
        yield f"http://127.0.0.1:{port}"
    finally:
        server.should_exit = True
        thread.join(timeout=5)


@pytest.fixture
def stub_control():
    stub_app.state.return_model = None
    stub_app.state.delay_s = 0.0
    yield stub_app
    stub_app.state.return_model = None
    stub_app.state.delay_s = 0.0


@pytest.fixture
def gateway_seed(client, monkeypatch):
    monkeypatch.setenv("STUB_UPSTREAM_KEY", UPSTREAM_KEY)
    database = client.app.state.gateway_db
    at = now_ms()
    period_start = at - 86_400_000
    period_end = at + 30 * 86_400_000
    with database.transaction() as connection:
        connection.execute(
            "INSERT OR IGNORE INTO mt_users(id,email,password_hash,status,created_at_ms,updated_at_ms) VALUES(?,?,?,?,?,?)",
            (USER_ID, "gateway-test@example.invalid", "x", "active", at, at),
        )
        connection.execute(
            "INSERT OR IGNORE INTO mt_orgs(id,name,status,created_at_ms,updated_at_ms) VALUES(?,?,?,?,?)",
            (ORG_ID, "Gateway Test Org", "active", at, at),
        )
        connection.execute(
            "INSERT OR IGNORE INTO mt_memberships(org_id,user_id,role,created_at_ms) VALUES(?,?,?,?)",
            (ORG_ID, USER_ID, "owner", at),
        )
        connection.execute(
            """INSERT OR IGNORE INTO mt_quota_balances
            (org_id,unit,period_start_ms,period_end_ms,granted,consumed,soft_limit,hard_limit,overage_policy,updated_at_ms)
            VALUES(?, 'token', ?, ?, 1000000, 0, 900000, 1000000, 'reject', ?)""",
            (ORG_ID, period_start, period_end, at),
        )
        connection.execute(
            """INSERT OR IGNORE INTO mt_quota_ledger
            (id,org_id,unit,period_start_ms,granted_delta,consumed_delta,delta,reason,source_type,source_id,created_at_ms)
            VALUES('seed_grant_ledger', ?, 'token', ?, 1000000, 0, 1000000, 'grant', 'period', 'seed', ?)""",
            (ORG_ID, period_start, at),
        )
        # 档位裁决需要有效权益：网关测试组织按个人商用档（cloud_starter）。
        connection.execute(
            """INSERT OR IGNORE INTO mt_orders
            (id,org_id,user_id,idempotency_key,plan_code,plan_version,plan_snapshot_json,
             campaign_snapshot_json,discount_minor,balance_applied_minor,amount_minor,payable_minor,
             currency,provider,status,callback_base_url,notify_url,created_at_ms,updated_at_ms,paid_at_ms)
            VALUES('ord_gateway_test',?,?,?, 'cloud_starter',1,'{}','{}',0,0,1000,1000,
                   'CNY','sandbox','paid','http://localhost','http://localhost',?,?,?)""",
            (ORG_ID, USER_ID, "gateway-test-order", at, at, at),
        )
        connection.execute(
            """INSERT OR IGNORE INTO mt_entitlements
            (id,org_id,plan_code,plan_version,source_order_id,status,starts_at_ms,ends_at_ms,created_at_ms)
            VALUES('ent_gateway_test',?,'cloud_starter',1,'ord_gateway_test','active',?,NULL,?)""",
            (ORG_ID, at, at),
        )
    return {"org_id": ORG_ID, "user_id": USER_ID, "database": database,
            "period_start_ms": period_start, "period_end_ms": period_end}


@pytest.fixture
def funded(client, gateway_seed, auth_headers):
    response = client.post(
        "/api/gateway/admin/quota/topup",
        json={"org_id": gateway_seed["org_id"], "amount_minor": 100000, "idempotency_key": "seed-topup"},
        headers=auth_headers,
    )
    assert response.status_code == 200, response.text
    return gateway_seed


@pytest.fixture
def self_hosted_channel(client, funded, stub_upstream, auth_headers):
    payload = {
        "name": "本地桩上游",
        "kind": "openai_self_hosted",
        "provider": "stub",
        "base_url": stub_upstream,
        "credential_kind": "env",
        "credential_ref": "STUB_UPSTREAM_KEY",
        "models": [{
            "public_id": "marguerite-m-lite",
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
    response = client.post("/api/gateway/admin/channels", json=payload, headers=auth_headers)
    assert response.status_code == 200, response.text
    return response.json()


@pytest.fixture
def gateway_key(client, funded, auth_headers):
    response = client.post(
        "/api/gateway/admin/keys",
        json={"org_id": funded["org_id"], "name": "测试密钥", "rpm": 0},
        headers=auth_headers,
    )
    assert response.status_code == 200, response.text
    body = response.json()
    return {"plaintext": body["key"], "info": body["key_info"]}


def snapshot(database, org_id: str) -> dict[str, Any]:
    with database.transaction() as connection:
        tables = {}
        for name in ("gw_channels", "gw_api_keys", "gw_requests", "gw_usage", "gw_reservations"):
            rows = connection.execute(f"SELECT * FROM {name}").fetchall()
            tables[name] = [dict(row) for row in rows]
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
