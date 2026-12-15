"""主应用真实接线 E2E：账户注册/验证 → 申请 → 一次性领取 → MCP 调用。"""
from __future__ import annotations

import json
import sqlite3
from pathlib import Path

from app.auth import hash_password
from tests.test_admin_ops import _register

PASSWORD = "correct horse battery"


def _promote_scopes(database_url: str, prefix: str) -> None:
    path = database_url.removeprefix("sqlite:///")
    with sqlite3.connect(path) as connection:
        row = connection.execute("SELECT id FROM mcp_api_keys WHERE prefix=?", (prefix,)).fetchone()
        assert row is not None
        connection.execute(
            "UPDATE mcp_api_keys SET scopes_json=? WHERE id=?",
            (json.dumps(["market.read", "account.read", "backtest.run", "paper.trade"]), row[0]),
        )
        connection.commit()


def test_full_application_claim_and_mcp_initialize(client, auth_headers, monkeypatch):
    monkeypatch.setenv("MCP_CLAIM_SECRET", "integration-test-claim-secret-32-bytes")
    user_id, org_id, csrf_headers = _register(client, "mcp-e2e@example.invalid")
    csrf = csrf_headers["X-CSRF-Token"]

    # 测试环境默认不强制邮箱验证；显式标记已验证以覆盖生产门槛。
    with sqlite3.connect(client.app.state.settings.database_url.removeprefix("sqlite:///")) as connection:
        connection.execute(
            "UPDATE mt_users SET email_verified_at_ms=1 WHERE id=?", (user_id,)
        )
        connection.commit()

    response = client.post("/api/mcp/v1/applications", headers={
        "X-CSRF-Token": csrf,
    }, json={
        "purpose": "个人研究助手查询行情并做回测与模拟盘验证",
        "scene": "local test client",
        "website_url": "",
        "agreement_version": "mcp-research-paper-2026-12-04",
        "agreement_accepted": True,
        "idempotency_key": "mcp-e2e-idem-1",
    })
    assert response.status_code == 201, response.text
    body = response.json()
    assert body["application"]["status"] == "approved"
    assert body["key"].startswith("mgmcp_")
    assert body["claim"]["token"]
    plaintext = body["key"]

    # 重复申请不得重新签发或回显 Key。
    replay = client.post("/api/mcp/v1/applications", headers={"X-CSRF-Token": csrf}, json={
        "purpose": "个人研究助手查询行情并做回测与模拟盘验证",
        "agreement_version": "mcp-research-paper-2026-12-04",
        "agreement_accepted": True,
        "idempotency_key": "mcp-e2e-idem-1",
    })
    assert replay.status_code == 200, replay.text
    assert replay.json()["key"] is None

    initialized = client.post("/api/mcp/v1", headers={
        "Authorization": f"Bearer {plaintext}",
    }, json={"jsonrpc": "2.0", "id": 1, "method": "initialize", "params": {
        "protocolVersion": "2025-03-26",
    }})
    assert initialized.status_code == 200, initialized.text
    assert initialized.json()["result"]["serverInfo"]["name"] == "marguerite-official-mcp"

    listed = client.post("/api/mcp/v1", headers={"Authorization": f"Bearer {plaintext}"}, json={
        "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {},
    })
    assert listed.status_code == 200
    names = {tool["name"] for tool in listed.json()["result"]["tools"]}
    assert "market.daily_bars" in names and "paper.account.create" in names

    # 自助 Key 默认无模拟盘 scope：必须 403，不能因已登录而绕过。
    denied = client.post("/api/mcp/v1", headers={"Authorization": f"Bearer {plaintext}"}, json={
        "jsonrpc": "2.0", "id": 3, "method": "tools/call",
        "params": {"name": "paper.account.create", "arguments": {}},
    })
    assert denied.status_code == 403, denied.text

    _promote_scopes(client.app.state.settings.database_url, body["key_info"]["prefix"])
    created = client.post("/api/mcp/v1", headers={"Authorization": f"Bearer {plaintext}"}, json={
        "jsonrpc": "2.0", "id": 4, "method": "tools/call",
        "params": {"name": "paper.account.create", "arguments": {
            "name": "E2E Paper", "initial_cash": "10000",
        }},
    })
    assert created.status_code == 200, created.text
    payload = created.json()["result"]["structuredContent"]
    account_id = payload["id"]
    assert account_id

    snapshot = client.post("/api/mcp/v1", headers={"Authorization": f"Bearer {plaintext}"}, json={
        "jsonrpc": "2.0", "id": 5, "method": "tools/call",
        "params": {"name": "paper.account.snapshot", "arguments": {"account_id": account_id}},
    })
    assert snapshot.status_code == 200
    totals = snapshot.json()["result"]["structuredContent"]["totals"]
    assert float(totals["cash_available"]) == 10000
    assert totals["identity_ok"] is True

    # 一次性领取：第一次成功，重放失败；领取接口不影响已签发 Key 的正常使用。
    claim = client.post("/api/mcp/v1/claims/consume", headers={"X-CSRF-Token": csrf}, json={
        "token": body["claim"]["token"],
    })
    assert claim.status_code == 200, claim.text
    assert claim.json().get("key") == plaintext or claim.json().get("plaintext") == plaintext
    replay_claim = client.post("/api/mcp/v1/claims/consume", headers={"X-CSRF-Token": csrf}, json={
        "token": body["claim"]["token"],
    })
    assert replay_claim.status_code in {409, 404}, replay_claim.text

    keys = client.get("/api/mcp/v1/keys", headers={"X-CSRF-Token": csrf})
    assert keys.status_code == 200
    assert plaintext not in keys.text
    assert "key_hash" not in keys.text


def test_anonymous_application_is_401(client):
    response = client.get("/api/mcp/v1/applications/me")
    assert response.status_code == 401


def test_hosted_mcp_pages_use_real_api_prefix_and_csrf_refresh():
    """静态契约：防止页面把 MCP 误拼成 /api/v1/mcp 或只依赖 session.csrf_token。

    浏览器完整 E2E（申请页加载 + 一次性领取）另行在生产执行；这里固定的是
    不依赖网络的最小回归面：所有 MCP 路径必须带 /api 前缀，公开 session 不含
    CSRF 时必须先调用 /auth/refresh。
    """
    root = Path(__file__).resolve().parents[2]
    account = (root / "server/app/account_static/account.js").read_text(encoding="utf-8")
    apply_js = (root / "website/mcp-apply.js").read_text(encoding="utf-8")
    claim_js = (root / "website/mcp-claim.js").read_text(encoding="utf-8")

    assert "path.indexOf('/api/') === 0 ? path : API + path" in account
    assert "/api/mcp/v1/keys" in account
    assert "/api/mcp/v1/applications/me" in account
    assert "api('/mcp/v1/" not in account
    for script in (apply_js, claim_js):
        assert "/api/v1/auth/refresh" in script
        assert "X-CSRF-Token" in script or "'X-CSRF-Token'" in script
    assert "history.replaceState(null, '', location.pathname)" in claim_js
