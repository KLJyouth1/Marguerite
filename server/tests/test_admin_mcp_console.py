"""官方 MCP 管理后台的 focused 契约与真实 MFA 接线测试。

只覆盖本控制台新增的审核/策略 UI 所依赖的合同；MCP 服务自身的完整状态机
由 tests/official_mcp 覆盖。
"""
from __future__ import annotations

import sqlite3
from pathlib import Path

from fastapi.testclient import TestClient

from tests.test_admin_ops import _register

ADMIN_ROOT = Path(__file__).resolve().parents[1] / "app" / "admin_static"


def _verify_admin_mfa(client: TestClient) -> str:
    pending = client.post(
        "/api/admin/login", json={"username": "owner", "password": "test-password"}
    )
    assert pending.status_code == 200, pending.text
    csrf = pending.json()["csrf_token"]
    verified = client.post(
        "/api/admin/login/key",
        json={"key": client.app.state.test_admin_key},
        headers={"X-Admin-CSRF": csrf},
    )
    assert verified.status_code == 200, verified.text
    return verified.json()["csrf_token"]


def _mark_email_verified(client: TestClient, user_id: str) -> None:
    database = client.app.state.settings.database_url.removeprefix("sqlite:///")
    with sqlite3.connect(database) as connection:
        connection.execute(
            "UPDATE mt_users SET email_verified_at_ms=1 WHERE id=?", (user_id,)
        )
        connection.commit()


def test_mcp_console_static_contract_and_no_secret_persistence() -> None:
    script = (ADMIN_ROOT / "admin.js").read_text(encoding="utf-8")
    styles = (ADMIN_ROOT / "admin.css").read_text(encoding="utf-8")
    page = (ADMIN_ROOT / "index.html").read_text(encoding="utf-8")

    assert "mcpdev" in script
    assert "MCP 开发者审核" in script
    assert "/api/mcp/v1/admin/applications?" in script
    assert "/api/mcp/v1/admin/applications/${encodeURIComponent(form.dataset.id)}/approve" in script
    assert "/api/mcp/v1/admin/applications/${encodeURIComponent(form.dataset.id)}/reject" in script
    assert "/api/mcp/v1/admin/keys/${encodeURIComponent(form.dataset.keyId)}/policy" in script
    assert "data-mcp-status" in script
    assert "data-mcp-policy-form" in script
    assert "active_key_id" in script
    assert "created === true" in script
    assert "created=false、key=null" in script
    assert "只显示一次，关闭后无法再次查看；邮件会自动发送" in script
    assert "X-Admin-CSRF" in script
    assert "./admin.js" in page and "./admin.css" in page

    for scope in ("market.read", "account.read", "backtest.run", "paper.trade"):
        assert scope in script

    start = script.index("/* ------------------------------------------------------------ 官方 MCP 审核")
    end = script.index("const renderers = {", start)
    mcp_code = script[start:end]
    assert "localStorage" not in mcp_code
    assert "sessionStorage" not in mcp_code
    assert "console.log" not in mcp_code
    assert "console.debug" not in mcp_code
    # 管理员列表不保证返回当前 Key 策略，不得退化成普通用户的 /keys?application_id= 调用。
    assert "/api/mcp/v1/keys?" not in mcp_code
    assert ".mcp-app-card" in styles
    assert "@media (max-width: 720px)" in styles


def test_admin_mfa_can_review_and_update_policy_on_real_app(
    client: TestClient, monkeypatch
) -> None:
    monkeypatch.setenv("MCP_CLAIM_SECRET", "admin-mcp-console-test-secret-32-bytes")
    monkeypatch.setattr(client.app.state, "mcp_auto_email", False)
    user_id, _org_id, user_headers = _register(client, "mcp-console-review@example.invalid")
    _mark_email_verified(client, user_id)

    submitted = client.post(
        "/api/mcp/v1/applications",
        headers=user_headers,
        json={
            "purpose": "我要荐股、代客理财并保证收益，还要自动交易",
            "scene": "高风险人工审核 focused fixture",
            "website_url": "https://example.invalid/mcp-console",
            "agreement_version": "mcp-console-test-v1",
            "agreement_accepted": True,
            "idempotency_key": "mcp-console-review-idem-1",
        },
    )
    assert submitted.status_code == 201, submitted.text
    application = submitted.json()["application"]
    assert application["status"] == "pending"
    application_id = application["id"]

    second_user_id, _second_org, second_headers = _register(
        client, "mcp-console-reject@example.invalid"
    )
    _mark_email_verified(client, second_user_id)
    second_submitted = client.post(
        "/api/mcp/v1/applications",
        headers=second_headers,
        json={
            "purpose": "内幕消息、付费荐股、承诺收益并代客操盘",
            "scene": "focused 拒绝流程夹具",
            "website_url": "",
            "agreement_version": "mcp-console-test-v1",
            "agreement_accepted": True,
            "idempotency_key": "mcp-console-reject-idem-1",
        },
    )
    assert second_submitted.status_code == 201, second_submitted.text
    rejected_application_id = second_submitted.json()["application"]["id"]

    # 普通前台会话不能调用管理员审核列表。
    denied = client.get("/api/mcp/v1/admin/applications?status=pending")
    assert denied.status_code == 403, denied.text

    csrf = _verify_admin_mfa(client)
    admin_headers = {"X-Admin-CSRF": csrf}
    listed = client.get(
        "/api/mcp/v1/admin/applications?status=pending&limit=100&offset=0",
        headers=admin_headers,
    )
    assert listed.status_code == 200, listed.text
    rows = listed.json()["applications"]
    assert any(row["id"] == application_id for row in rows)
    row = next(row for row in rows if row["id"] == application_id)
    assert row["risk_level"] == "high"
    assert row["risk_flags"]
    assert row["purpose"] and row["email"]

    rejected = client.post(
        f"/api/mcp/v1/admin/applications/{rejected_application_id}/reject",
        headers=admin_headers,
        json={"reason": "focused 资料与用途不符合接入规则"},
    )
    assert rejected.status_code == 200, rejected.text
    assert rejected.json()["status"] == "rejected"
    assert rejected.json()["review_reason"] == "focused 资料与用途不符合接入规则"
    rejected_list = client.get(
        "/api/mcp/v1/admin/applications?status=rejected&limit=100&offset=0",
        headers=admin_headers,
    )
    assert rejected_list.status_code == 200, rejected_list.text
    rejected_row = next(
        item for item in rejected_list.json()["applications"]
        if item["id"] == rejected_application_id
    )
    assert rejected_row["review_reason"] == "focused 资料与用途不符合接入规则"

    approved = client.post(
        f"/api/mcp/v1/admin/applications/{application_id}/approve",
        headers=admin_headers,
        json={
            "reason": "focused 人工复核通过",
            "scopes": ["market.read", "account.read", "backtest.run"],
            "rpm": 37,
        },
    )
    assert approved.status_code == 200, approved.text
    result = approved.json()
    assert result["created"] is True
    assert result["key"].startswith("mgmcp_")
    assert result["claim"]["token"]
    key_id = result["key_info"]["id"]
    assert result["key_info"]["scopes"] == [
        "account.read", "backtest.run", "market.read"
    ]
    assert result["key_info"]["rpm"] == 37
    plaintext = result["key"]
    claim_token = result["claim"]["token"]

    # 重复批准是幂等重放：created=false/key=null，不应被 UI 当成失败或再次签发。
    replay = client.post(
        f"/api/mcp/v1/admin/applications/{application_id}/approve",
        headers=admin_headers,
        json={"reason": "重复点击"},
    )
    assert replay.status_code == 200, replay.text
    assert replay.json()["created"] is False
    assert replay.json()["key"] is None
    assert replay.json()["claim"] is None
    assert replay.json()["key_info"]["id"] == key_id

    policy = client.post(
        f"/api/mcp/v1/admin/keys/{key_id}/policy",
        headers=admin_headers,
        json={"scopes": ["market.read"], "rpm": 30, "reason": "focused 最小权限"},
    )
    assert policy.status_code == 200, policy.text
    key_view = policy.json()
    assert key_view["id"] == key_id
    assert key_view["scopes"] == ["market.read"]
    assert key_view["rpm"] == 30
    assert plaintext not in policy.text and claim_token not in policy.text
    assert "key_hash" not in policy.text

    approved_list = client.get(
        "/api/mcp/v1/admin/applications?status=approved&limit=100&offset=0",
        headers=admin_headers,
    )
    assert approved_list.status_code == 200, approved_list.text
    current = next(
        row for row in approved_list.json()["applications"] if row["id"] == application_id
    )
    assert current["active_key_id"] == key_id
    assert current["status"] == "approved"
    assert plaintext not in approved_list.text and claim_token not in approved_list.text
