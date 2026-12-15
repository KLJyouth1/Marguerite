"""GitHub App 集成（server/app/github_app_api.py）的红线。

1. 管理端点必须 owner 角色（无凭据 401），且任何响应都不回显密钥明文；
2. webhook 在未配置 secret 时必须 fail-closed 拒收（401），不猜测、不降级；
3. 签名不匹配的 webhook 必须被拒且不得落库；
4. 签名正确的 webhook 落库并维护安装列表。
"""
from __future__ import annotations

import hashlib
import hmac
import json

import pytest

WEBHOOK_SECRET = "whsec-test-only-not-a-real-secret"
CLIENT_SECRET = "ghcs-test-only-not-a-real-secret"


@pytest.fixture()
def github_client(client, monkeypatch: pytest.MonkeyPatch):
    """GitHub 集成的密钥信封依赖 GW_SECRET_KEY；缺它时 seal 会 fail-closed。"""
    monkeypatch.setenv("GW_SECRET_KEY", "test-gateway-secret-key-for-github")
    return client


def _save_config(github_client, auth_headers, *, webhook_secret: str = WEBHOOK_SECRET):
    response = github_client.put(
        "/api/admin/github/config",
        headers=auth_headers,
        json={
            "app_id": "123456",
            "app_slug": "marguerite",
            "client_id": "Iv1.testclientid",
            "client_secret": CLIENT_SECRET,
            "webhook_secret": webhook_secret,
        },
    )
    assert response.status_code == 200, response.text
    return response


def _sign(secret: str, body: bytes) -> str:
    return "sha256=" + hmac.new(secret.encode("utf-8"), body, hashlib.sha256).hexdigest()


def test_github_admin_endpoints_require_owner(github_client):
    for path in ("/api/admin/github/config", "/api/admin/github/events", "/api/admin/github/installations"):
        response = github_client.get(path)
        assert response.status_code == 401, (path, response.status_code, response.text)


def test_github_config_roundtrip_never_echoes_secrets(github_client, auth_headers):
    empty = github_client.get("/api/admin/github/config", headers=auth_headers)
    assert empty.status_code == 200, empty.text
    assert empty.json() == {"configured": False}

    _save_config(github_client, auth_headers)

    loaded = github_client.get("/api/admin/github/config", headers=auth_headers)
    assert loaded.status_code == 200, loaded.text
    body = loaded.json()
    assert body["configured"] is True
    assert body["app_id"] == "123456"
    assert body["client_id"] == "Iv1.testclientid"
    assert body["has_client_secret"] is True
    assert body["has_webhook_secret"] is True
    # 密钥只以「是否已配置」出现，任何形式的明文/密文都不得进响应体。
    assert CLIENT_SECRET not in loaded.text
    assert WEBHOOK_SECRET not in loaded.text
    assert "client_secret" not in body
    assert "webhook_secret" not in body


def test_webhook_fails_closed_when_secret_not_configured(github_client):
    body = json.dumps({"action": "created"}).encode("utf-8")
    response = github_client.post(
        "/api/github/webhook",
        content=body,
        headers={
            "X-GitHub-Delivery": "delivery-1",
            "X-GitHub-Event": "ping",
            "X-Hub-Signature-256": _sign("anything", body),
            "Content-Type": "application/json",
        },
    )
    assert response.status_code == 401, response.text
    assert response.json()["error"] == "WEBHOOK_SECRET_NOT_CONFIGURED"


def test_webhook_rejects_bad_signature_and_does_not_persist(github_client, auth_headers):
    _save_config(github_client, auth_headers)
    body = json.dumps({"action": "created"}).encode("utf-8")
    response = github_client.post(
        "/api/github/webhook",
        content=body,
        headers={
            "X-GitHub-Delivery": "delivery-bad",
            "X-GitHub-Event": "ping",
            "X-Hub-Signature-256": _sign("wrong-secret", body),
            "Content-Type": "application/json",
        },
    )
    assert response.status_code == 401, response.text
    assert response.json()["error"] == "SIGNATURE_MISMATCH"

    events = github_client.get("/api/admin/github/events", headers=auth_headers)
    assert events.status_code == 200, events.text
    assert events.json()["events"] == []


def test_webhook_accepts_valid_signature_and_tracks_installation(github_client, auth_headers):
    _save_config(github_client, auth_headers)
    body = json.dumps({
        "action": "created",
        "installation": {"id": 987654, "repository_selection": "all"},
        "sender": {"login": "marguerite-org", "type": "Organization"},
    }).encode("utf-8")
    response = github_client.post(
        "/api/github/webhook",
        content=body,
        headers={
            "X-GitHub-Delivery": "delivery-ok",
            "X-GitHub-Event": "installation",
            "X-Hub-Signature-256": _sign(WEBHOOK_SECRET, body),
            "Content-Type": "application/json",
        },
    )
    assert response.status_code == 200, response.text
    assert response.json()["delivery"] == "delivery-ok"

    events = github_client.get("/api/admin/github/events", headers=auth_headers).json()["events"]
    assert len(events) == 1, events
    assert events[0]["delivery_id"] == "delivery-ok"
    assert events[0]["event"] == "installation"
    assert events[0]["verified"] is True

    installations = github_client.get(
        "/api/admin/github/installations", headers=auth_headers
    ).json()["installations"]
    assert len(installations) == 1, installations
    assert installations[0]["installation_id"] == 987654
    assert installations[0]["account_login"] == "marguerite-org"
    assert installations[0]["status"] == "active"


def test_webhook_requires_github_headers(github_client, auth_headers):
    _save_config(github_client, auth_headers)
    body = b"{}"
    response = github_client.post(
        "/api/github/webhook",
        content=body,
        headers={"X-Hub-Signature-256": _sign(WEBHOOK_SECRET, body)},
    )
    assert response.status_code == 400, response.text
    assert response.json()["error"] == "MISSING_GITHUB_HEADERS"
