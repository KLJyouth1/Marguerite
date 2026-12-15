"""蜜罐自动封禁闭环（O6 安全二阶段）。

链路：注册表单隐藏字段命中 → DefenseEngine 记滥用信号 → 窗口内达阈值封 IP
（首犯 1h，递进 24h/7 天）→ 封禁期内注册与登录统一 403。
红线：内部地址/非法 IP 永不封禁；引擎故障 fail-open；公网对端不能伪造 X-Real-IP。
"""
from __future__ import annotations

from fastapi.testclient import TestClient

from app.superbrain.defense_api import get_engine

PASSWORD = "correct horse battery"


def _agreements(client: TestClient) -> list[dict]:
    return [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]


def _payload(email: str, agreements: list[dict], honeypot: str = "") -> dict:
    return {
        "email": email,
        "password": PASSWORD,
        "org_name": "Honeypot Org",
        "device_name": "pytest",
        "agreements": agreements,
        "middle_name_hp": honeypot,
    }


def _client_from(app, ip: str, headers: dict[str, str] | None = None) -> TestClient:
    return TestClient(app, client=(ip, 40000), headers=headers)


def test_honeypot_threshold_bans_ip_and_blocks_register_and_login(client: TestClient):
    app = client.app
    public = "203.0.113.9"
    attacker = _client_from(app, public)
    agreements = _agreements(attacker)
    # 阈值 2（DefenseConfig.honeypot_threshold）：两次命中触发封禁。
    for i in range(2):
        denied = attacker.post(
            "/api/v1/auth/register",
            json=_payload(f"bot{i}@example.invalid", agreements, "bot"),
        )
        assert denied.status_code == 400, denied.text
    engine = get_engine()
    assert engine.is_ip_blocked(public), "两次蜜罐命中后必须封禁该 IP"

    # 封禁期内：表单干净也不放行；注册与登录同一口径（403 IP_BLOCKED）。
    blocked = attacker.post(
        "/api/v1/auth/register",
        json=_payload("clean@example.invalid", agreements),
    )
    assert blocked.status_code == 403, blocked.text
    assert blocked.json().get("code") == "IP_BLOCKED"
    login = attacker.post("/api/v1/auth/login", json={
        "email": "clean@example.invalid", "password": PASSWORD, "device_name": "pytest",
    })
    assert login.status_code == 403, login.text


def test_internal_ip_honeypot_never_banned(client: TestClient):
    app = client.app
    internal = _client_from(app, "127.0.0.1")
    agreements = _agreements(internal)
    for i in range(3):
        resp = internal.post(
            "/api/v1/auth/register",
            json=_payload(f"internal{i}@example.invalid", agreements, "bot"),
        )
        assert resp.status_code == 400, resp.text
    assert not get_engine().is_ip_blocked("127.0.0.1"), "回环地址永不封禁"


def test_x_real_ip_trusted_from_internal_proxy_peer(client: TestClient):
    app = client.app
    real = "198.51.100.7"
    proxy = _client_from(app, "127.0.0.1", headers={"X-Real-IP": real})
    agreements = _agreements(proxy)
    for i in range(2):
        resp = proxy.post(
            "/api/v1/auth/register",
            json=_payload(f"xff{i}@example.invalid", agreements, "bot"),
        )
        assert resp.status_code == 400, resp.text
    assert get_engine().is_ip_blocked(real), "内网对端（Nginx）透传的 X-Real-IP 必须被信任"


def test_public_peer_cannot_spoof_x_real_ip(client: TestClient):
    app = client.app
    peer = "203.0.113.10"
    spoofed = "198.51.100.99"
    attacker = _client_from(app, peer, headers={"X-Real-IP": spoofed})
    agreements = _agreements(attacker)
    for i in range(2):
        attacker.post(
            "/api/v1/auth/register",
            json=_payload(f"spoof{i}@example.invalid", agreements, "bot"),
        )
    engine = get_engine()
    assert engine.is_ip_blocked(peer), "封禁应落在真实 TCP 对端"
    assert not engine.is_ip_blocked(spoofed), "公网对端伪造的 X-Real-IP 不得被采信"
