"""找回密码（/api/v1/auth/password/forgot）的枚举与限流红线。

1. 已注册 / 未注册邮箱必须返回完全同形的响应（不可枚举）；
2. 未注册邮箱的响应里不得出现可用的重置令牌；
3. 同一邮箱连续请求必须被冷却（429），不能被用来邮件轰炸；
4. 同一来源 IP 的请求必须有窗口上限，且节流表条目有硬上限。
"""
from __future__ import annotations

from app.multitenant import auth as auth_module

PASSWORD = "correct horse battery"


def _agreements(client) -> list[dict]:
    return [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]


def _register(client, email: str) -> None:
    response = client.post("/api/v1/auth/register", json={
        "email": email,
        "password": PASSWORD,
        "kind": "personal",
        "agreements": _agreements(client),
    })
    assert response.status_code == 201, response.text


def _forgot(client, email: str):
    return client.post("/api/v1/auth/password/forgot", json={"email": email})


def test_forgot_password_is_indistinguishable_for_known_and_unknown_email(client):
    _register(client, "known-recovery@example.invalid")

    known = _forgot(client, "known-recovery@example.invalid")
    unknown = _forgot(client, "ghost-recovery@example.invalid")

    assert known.status_code == unknown.status_code == 200, (known.text, unknown.text)
    known_delivery = known.json()["delivery"]
    unknown_delivery = unknown.json()["delivery"]
    assert set(known_delivery) == set(unknown_delivery), (known_delivery, unknown_delivery)
    for field in ("mode", "result", "base_url_snapshot", "warning"):
        assert known_delivery[field] == unknown_delivery[field], field

    # 未注册邮箱不得被凭空造出可用令牌：拿它的调试链接去重置必须失败。
    token = unknown_delivery["debug_url"].split("token=", 1)[1]
    reset = client.post(
        "/api/v1/auth/password/reset",
        json={"token": token, "password": "another horse battery"},
    )
    assert reset.status_code == 410, reset.text


def test_forgot_password_applies_per_email_cooldown(client):
    _register(client, "cooldown-recovery@example.invalid")

    first = _forgot(client, "cooldown-recovery@example.invalid")
    assert first.status_code == 200, first.text

    second = _forgot(client, "cooldown-recovery@example.invalid")
    assert second.status_code == 429, second.text
    assert second.json()["code"] == "RECOVERY_RATE_LIMITED"


def test_forgot_password_ip_window_limit_blocks_mail_bombing(client):
    _register(client, "bomb-known@example.invalid")

    statuses = [_forgot(client, f"bomb-{index}@example.invalid").status_code for index in range(25)]

    assert 429 in statuses, statuses
    assert statuses[-1] == 429, statuses
    # 限流判定不得依赖邮箱是否存在，否则 429 本身就是枚举侧信道。
    assert _forgot(client, "bomb-known@example.invalid").status_code == 429


def test_recovery_throttle_bounds_tracked_keys():
    throttle = auth_module._RecoveryThrottle(max_entries=64)

    for index in range(5_000):
        throttle.check(email=f"user{index}@example.invalid", client_ip=f"10.0.{index // 256}.{index % 256}")

    assert throttle.entry_count() <= 64, throttle.entry_count()


def test_reset_email_link_redirects_to_account_reset_view(client):
    """邮件里的重置链接是 GET：必须 302 到账户页重置视图并原样带上 token。"""
    response = client.get(
        "/api/v1/auth/password/reset?token=abc123-_",
        follow_redirects=False,
    )
    assert response.status_code == 302, response.text
    location = response.headers["location"]
    assert location.endswith("/account/?mode=reset&token=abc123-_"), location


def test_reset_link_token_completes_password_reset(client, monkeypatch):
    """邮件链接落地（302）后，同一个 token 必须能在账户页完成重置。"""
    # 节流是进程级单例，前面用例已把来源 IP 窗口打满；本用例只验链路，隔离掉它。
    monkeypatch.setattr(auth_module, "_RECOVERY_THROTTLE", auth_module._RecoveryThrottle())
    _register(client, "link-recovery@example.invalid")
    delivery = _forgot(client, "link-recovery@example.invalid").json()["delivery"]
    token = delivery["debug_url"].split("token=", 1)[1]

    landing = client.get(f"/api/v1/auth/password/reset?token={token}", follow_redirects=False)
    assert landing.status_code == 302, landing.text
    assert f"token={token}" in landing.headers["location"], landing.headers["location"]

    reset = client.post(
        "/api/v1/auth/password/reset",
        json={"token": token, "password": "another horse battery"},
    )
    assert reset.status_code == 200, reset.text

