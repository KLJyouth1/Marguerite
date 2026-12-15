from __future__ import annotations

import json
import logging
from typing import Any

from fastapi.testclient import TestClient

from app.official_mcp.keys import hash_key
from app.official_mcp.protocol import RESEARCH_DISCLAIMER

from .conftest import auth, jsonrpc, rows


def approved_key(submit, **kwargs) -> tuple[str, dict[str, Any]]:
    response = submit(**kwargs)
    assert response.status_code == 201, response.text
    body = response.json()
    assert body["application"]["status"] == "approved"
    assert body["key"].startswith("mgmcp_")
    return body["key"], body


def test_initialize_list_and_real_tool_call(client: TestClient, submit):
    key, _ = approved_key(submit)
    headers = auth(key)

    initialized = client.post("/api/mcp/v1", headers=headers, json=jsonrpc(
        "initialize", params={"protocolVersion": "2025-03-26", "capabilities": {},
                              "clientInfo": {"name": "test-client", "version": "1"}}
    ))
    assert initialized.status_code == 200, initialized.text
    init_body = initialized.json()
    assert init_body["id"] == 1
    assert init_body["result"]["protocolVersion"] == "2025-03-26"
    assert init_body["result"]["serverInfo"]["name"] == "marguerite-official-mcp"

    listed = client.post("/api/mcp/v1", headers=headers, json=jsonrpc("tools/list", rpc_id=2))
    assert listed.status_code == 200, listed.text
    tools = listed.json()["result"]["tools"]
    assert {tool["name"] for tool in tools} == {"market.ping", "account.whoami"}
    assert all("inputSchema" in tool and "_meta" in tool for tool in tools)

    ping = client.post("/api/mcp/v1", headers=headers, json=jsonrpc(
        "tools/call", rpc_id=3, params={"name": "market.ping", "arguments": {}}
    ))
    assert ping.status_code == 200, ping.text
    result = ping.json()["result"]
    assert result["isError"] is False
    assert result["structuredContent"]["pong"] is True
    assert "不构成投资建议" in result["structuredContent"]["disclaimer"]

    who = client.post("/api/mcp/v1", headers=headers, json=jsonrpc(
        "tools/call", rpc_id=4, params={"name": "account.whoami", "arguments": {}}
    ))
    assert who.status_code == 200, who.text
    identity = who.json()["result"]["structuredContent"]
    assert identity["user_id"] == "usr_alice"
    # STK-03 红线：account.whoami 响应也必须带统一免责声明。
    assert identity["disclaimer"] == RESEARCH_DISCLAIMER
    assert identity["key_prefix"].startswith("mgmcp_")
    assert key not in who.text


def test_invalid_and_revoked_key_are_401(client: TestClient, submit):
    missing = client.post("/api/mcp/v1", json=jsonrpc("initialize"))
    assert missing.status_code == 401
    assert missing.json()["code"] == "INVALID_API_KEY"
    assert missing.headers["WWW-Authenticate"] == "Bearer"

    invalid = client.post("/api/mcp/v1", headers=auth("mgmcp_deadbeef_wrong"),
                          json=jsonrpc("initialize"))
    assert invalid.status_code == 401

    key, body = approved_key(submit)
    key_id = body["key_info"]["id"]
    revoked = client.post(f"/api/mcp/v1/keys/{key_id}/revoke", json={"reason": "test"},
                          headers=auth(key))
    # 管理路由使用用户会话 resolver；MCP Bearer 不是会话，测试里仍由 identity_state 授权。
    assert revoked.status_code == 200, revoked.text
    after = client.post("/api/mcp/v1", headers=auth(key), json=jsonrpc("ping"))
    assert after.status_code == 401
    assert after.json()["code"] == "KEY_REVOKED"


def test_missing_scope_is_403_and_unknown_tool_is_rpc_error(client: TestClient, submit, database):
    key, body = approved_key(submit)
    with database.transaction() as connection:
        connection.execute(
            "UPDATE mcp_api_keys SET scopes_json=? WHERE id=?",
            (json.dumps(["market.read"]), body["key_info"]["id"]),
        )
    forbidden = client.post("/api/mcp/v1", headers=auth(key), json=jsonrpc(
        "tools/call", params={"name": "account.whoami", "arguments": {}}
    ))
    assert forbidden.status_code == 403
    rpc_error = forbidden.json()["error"]
    assert rpc_error["data"]["code"] == "INSUFFICIENT_SCOPE"
    assert rpc_error["data"]["required_scope"] == "account.read"

    unknown = client.post("/api/mcp/v1", headers=auth(key), json=jsonrpc(
        "tools/call", rpc_id=9, params={"name": "stock.not_registered", "arguments": {}}
    ))
    assert unknown.status_code == 200
    assert unknown.json()["error"]["code"] == -32602


def test_rpm_429_and_retry_after(client: TestClient, submit, database):
    key, body = approved_key(submit)
    with database.transaction() as connection:
        connection.execute("UPDATE mcp_api_keys SET rpm=1 WHERE id=?", (body["key_info"]["id"],))
    first = client.post("/api/mcp/v1", headers=auth(key), json=jsonrpc("ping", rpc_id=1))
    assert first.status_code == 200, first.text
    second = client.post("/api/mcp/v1", headers=auth(key), json=jsonrpc("ping", rpc_id=2))
    assert second.status_code == 429
    assert second.json()["code"] == "RATE_LIMITED"
    assert int(second.headers["Retry-After"]) >= 1


def test_jsonrpc_errors_notification_batch_and_body_limit(client: TestClient, submit):
    key, _ = approved_key(submit)
    headers = auth(key)

    invalid = client.post(
        "/api/mcp/v1", headers={**headers, "Content-Type": "application/json"},
        content=b"{not-json",
    )
    assert invalid.status_code == 400
    assert invalid.json()["error"]["code"] == -32700

    bad_request = client.post("/api/mcp/v1", headers=headers,
                              json={"jsonrpc": "2.0", "id": 1, "method": 123})
    assert bad_request.status_code == 200
    assert bad_request.json()["error"]["code"] == -32600

    missing_method = client.post("/api/mcp/v1", headers=headers,
                                 json=jsonrpc("does/not.exist", rpc_id=5))
    assert missing_method.json()["error"]["code"] == -32601

    bad_params = client.post("/api/mcp/v1", headers=headers, json=jsonrpc(
        "tools/call", params={"name": "market.ping", "arguments": {"unexpected": 1}}
    ))
    assert bad_params.json()["error"]["code"] == -32602

    notification = client.post("/api/mcp/v1", headers=headers, json={
        "jsonrpc": "2.0", "method": "notifications/initialized", "params": {}
    })
    assert notification.status_code == 202
    assert notification.content == b""

    batch = client.post("/api/mcp/v1", headers=headers, json=[
        jsonrpc("ping", rpc_id=10), jsonrpc("tools/list", rpc_id=11),
    ])
    assert batch.status_code == 200
    assert [item["id"] for item in batch.json()] == [10, 11]

    too_many = client.post("/api/mcp/v1", headers=headers,
                           json=[jsonrpc("ping", rpc_id=i) for i in range(11)])
    assert too_many.status_code == 400
    assert too_many.json()["error"]["code"] == -32600

    oversized = client.post("/api/mcp/v1", headers=headers,
                            content=b" " * (1024 * 1024 + 1))
    assert oversized.status_code == 413


def test_audit_and_get_never_expose_key_hash_or_plaintext(client: TestClient, submit, database, caplog):
    caplog.set_level(logging.INFO)
    key, body = approved_key(submit)
    digest = hash_key(key)
    client.post("/api/mcp/v1", headers=auth(key), json=jsonrpc("tools/list"))
    listing = client.get("/api/mcp/v1/keys")
    assert listing.status_code == 200
    listing_text = listing.text
    assert key not in listing_text
    assert digest not in listing_text
    assert "key_hash" not in listing_text

    db_rows = rows(database, "mcp_api_keys")
    assert len(db_rows) == 1
    assert db_rows[0]["key_hash"] == digest
    assert key not in json.dumps(db_rows, ensure_ascii=False)

    audit_rows = rows(database, "mcp_key_audit")
    assert audit_rows
    serialized_audit = json.dumps(audit_rows, ensure_ascii=False)
    assert key not in serialized_audit
    assert digest not in serialized_audit
    assert "Authorization" not in serialized_audit
    assert key not in caplog.text

    detail = {"plaintext": key, "api_key": key, "nested": {"token": key, "safe": "ok"}}
    from app.official_mcp.keys import write_audit
    with database.transaction() as connection:
        write_audit(connection, action="test.sanitize", result="success", key=db_rows[0],
                    detail=detail)
    sanitized = [row for row in rows(database, "mcp_key_audit")
                 if row["action"] == "test.sanitize"][0]
    assert key not in sanitized["detail_json"]
    assert "[redacted]" in sanitized["detail_json"]
