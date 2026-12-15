"""卖家身份打通 + 买家自助端点（P0 / W2）的端到端契约测试。

覆盖四条红线：
1. 无权访问时三个自助端点都是 401（未登录）；
2. 站点注册在同一事务里落 buyer_identity，且 mt_user_id 正确；
3. 同邮箱建号/激活后 license_user_id 合并进同一身份行，mt_user_id 不被抹掉；
4. 跨邮箱激活 403；三个端点只返回当前登录主体自己的数据；分页上限生效。
"""
from __future__ import annotations

from contextlib import closing

import pytest

from app import buyer_identity
from app.auth import hash_password
from app.db import connect
from app.ecosystem.service import current_agreements
from app.multitenant.auth import AuthService
from app.multitenant.db import Database

PASSWORD = "correct horse battery"
LICENSE_PASSWORD = "license-password-123"
CREATED_AT = "2026-11-26T00:00:00+08:00"

ACCOUNT_PATHS = (
    "/api/v1/account/orders",
    "/api/v1/account/licenses",
    "/api/v1/account/devices",
)


def _conn(client):
    return closing(connect(client.app.state.settings.database_url))


def _agreements(client) -> list[dict]:
    with _conn(client) as connection:
        return [
            {"code": item["code"], "version": item["version"]}
            for item in current_agreements(connection, "register")
        ]


def _register(client, email: str, org_name: str) -> dict:
    database = client.app.state.gateway_db or Database(client.app.state.settings.database_url)
    service = AuthService(
        database,
        privacy_salt=client.app.state.settings.privacy_salt,
        mail_mode="sandbox",
    )
    return service.register(
        email=email,
        password=PASSWORD,
        org_name=org_name,
        device_name="pytest",
        client_ip="127.0.0.1",
        base_url="http://127.0.0.1",
        agreements=_agreements(client),
    )


def _session(result: dict) -> dict:
    return {"marguerite_mt_access": result["session"]["access_token"]}


def _create_license_user(client, email: str, *, tier_id: str = "personal_commercial") -> str:
    license_user_id = f"lu-{email.split('@')[0]}"
    with _conn(client) as connection:
        connection.execute(
            "INSERT INTO license_users (id,email,password_hash,created_at) VALUES (?,?,?,?)",
            (license_user_id, email, hash_password(LICENSE_PASSWORD), CREATED_AT),
        )
        connection.execute(
            "INSERT INTO licenses (id,user_id,tier_id,activated_at,source) VALUES (?,?,?,?,'manual')",
            (f"lic-{license_user_id}", license_user_id, tier_id, CREATED_AT),
        )
        connection.commit()
    return license_user_id


def _insert_order(client, org_id: str, user_id: str, order_id: str, created_at_ms: int) -> None:
    with _conn(client) as connection:
        connection.execute(
            """INSERT INTO mt_orders
            (id,org_id,user_id,idempotency_key,plan_code,plan_version,plan_snapshot_json,
             campaign_snapshot_json,amount_minor,payable_minor,currency,provider,status,
             callback_base_url,notify_url,created_at_ms,updated_at_ms)
            VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)""",
            (order_id, org_id, user_id, f"idem-{order_id}", "cloud_starter", 1, "{}", "{}",
             1000, 1000, "CNY", "sandbox", "created",
             "http://127.0.0.1", "http://127.0.0.1/api/v1/payments/sandbox/callback",
             created_at_ms, created_at_ms),
        )
        connection.commit()


def _insert_device_grant(client, user_id: str, org_id: str, user_code: str, created_at_ms: int) -> None:
    with _conn(client) as connection:
        connection.execute(
            """INSERT INTO desktop_device_grants
            (device_code_hash,user_code,client_name,status,user_id,org_id,base_url_snapshot,
             interval_seconds,created_at_ms,expires_at_ms)
            VALUES(?,?,?,?,?,?,?,?,?,?)""",
            (f"hash-{user_code}", user_code, "Marguerite Desktop", "approved", user_id, org_id,
             "http://127.0.0.1", 5, created_at_ms, created_at_ms + 900_000),
        )
        connection.commit()


@pytest.mark.parametrize("path", ACCOUNT_PATHS)
def test_account_endpoints_require_session(client, path):
    response = client.get(path)
    assert response.status_code == 401, response.text
    assert response.json()["code"] == "UNAUTHORIZED"


def test_register_creates_buyer_identity_row(client):
    result = _register(client, "identity-register@example.invalid", "Identity Org")
    with _conn(client) as connection:
        row = buyer_identity.find_by_mt_user(connection, result["user"]["id"])
    assert row is not None
    assert row["email"] == "identity-register@example.invalid"
    assert row["mt_user_id"] == result["user"]["id"]
    assert row["mt_org_id"] == result["org"]["id"]
    assert row["license_user_id"] is None


def test_same_email_license_activation_merges_identity(client):
    result = _register(client, "merge@example.invalid", "Merge Org")
    license_user_id = _create_license_user(client, "merge@example.invalid")

    activated = client.post(
        "/api/license/activate",
        json={"email": "merge@example.invalid", "password": LICENSE_PASSWORD},
    )
    assert activated.status_code == 201, activated.text

    with _conn(client) as connection:
        identity = buyer_identity.find_by_mt_user(connection, result["user"]["id"])
        license_row = connection.execute(
            "SELECT mt_user_id,mt_org_id FROM license_users WHERE id=?", (license_user_id,),
        ).fetchone()
    assert identity["license_user_id"] == license_user_id
    assert identity["mt_user_id"] == result["user"]["id"], "授权合并不得抹掉站点账号绑定"
    assert identity["mt_org_id"] == result["org"]["id"]
    assert license_row["mt_user_id"] == result["user"]["id"]
    assert license_row["mt_org_id"] == result["org"]["id"]


def test_cross_email_activation_is_forbidden(client):
    site = _register(client, "cross-a@example.invalid", "Cross Org")
    license_user_id = _create_license_user(client, "cross-b@example.invalid")
    # 模拟历史错误绑定：授权账号被回填成另一个邮箱的站点账号。
    with _conn(client) as connection:
        connection.execute(
            "UPDATE license_users SET mt_user_id=?,mt_org_id=? WHERE id=?",
            (site["user"]["id"], site["org"]["id"], license_user_id),
        )
        connection.commit()

    response = client.post(
        "/api/license/activate",
        json={"email": "cross-b@example.invalid", "password": LICENSE_PASSWORD},
    )
    assert response.status_code == 403, response.text
    assert response.json()["code"] == "IDENTITY_EMAIL_MISMATCH"


def test_selfservice_endpoints_only_expose_own_data(client):
    first = _register(client, "scope-a@example.invalid", "Scope A")
    second = _register(client, "scope-b@example.invalid", "Scope B")
    _insert_order(client, first["org"]["id"], first["user"]["id"], "order-a", 1_000)
    _insert_order(client, second["org"]["id"], second["user"]["id"], "order-b", 2_000)
    _create_license_user(client, "scope-a@example.invalid")
    activated = client.post(
        "/api/license/activate",
        json={"email": "scope-a@example.invalid", "password": LICENSE_PASSWORD},
    )
    assert activated.status_code == 201, activated.text
    _insert_device_grant(client, first["user"]["id"], first["org"]["id"], "AAAA-AAAA", 3_000)
    _insert_device_grant(client, second["user"]["id"], second["org"]["id"], "BBBB-BBBB", 4_000)

    own_orders = client.get("/api/v1/account/orders", cookies=_session(first))
    other_orders = client.get("/api/v1/account/orders", cookies=_session(second))
    # 注册即授试用订单（bec1cb7f，created_at=真实注册时间，晚于用例插入的
    #  epoch 级时间戳），按 created_at 倒序排最前；两组织的试用订单互不可见。
    assert [item["id"] for item in own_orders.json()["items"]] == [
        first["trial"]["order"]["id"], "order-a",
    ]
    assert [item["id"] for item in other_orders.json()["items"]] == [
        second["trial"]["order"]["id"], "order-b",
    ]

    own_licenses = client.get("/api/v1/account/licenses", cookies=_session(first)).json()
    other_licenses = client.get("/api/v1/account/licenses", cookies=_session(second)).json()
    assert own_licenses["email"] == "scope-a@example.invalid"
    assert [item["tier_id"] for item in own_licenses["licenses"]] == ["personal_commercial"]
    assert other_licenses["licenses"] == []
    assert other_licenses["market_licenses"] == []

    own_devices = client.get("/api/v1/account/devices", cookies=_session(first)).json()["items"]
    other_devices = client.get("/api/v1/account/devices", cookies=_session(second)).json()["items"]
    assert [item["user_code"] for item in own_devices] == ["AAAA-AAAA"]
    assert [item["user_code"] for item in other_devices] == ["BBBB-BBBB"]
    assert set(own_devices[0]) == {"user_code", "client_name", "status", "created_at_ms", "expires_at_ms"}


def test_orders_pagination_cursor_and_limit_cap(client):
    account = _register(client, "paging@example.invalid", "Paging Org")
    for offset, order_id in enumerate(("order-1", "order-2", "order-3"), start=1):
        _insert_order(client, account["org"]["id"], account["user"]["id"], order_id, offset * 1_000)
    # 共 4 单：注册试用订单（created_at 最新）+ 三张插入单；倒序分页。
    trial_id = account["trial"]["order"]["id"]

    first_page = client.get(
        "/api/v1/account/orders", params={"limit": 2}, cookies=_session(account),
    )
    assert first_page.status_code == 200, first_page.text
    payload = first_page.json()
    assert [item["id"] for item in payload["items"]] == [trial_id, "order-3"]
    assert payload["next_cursor"]

    second_page = client.get(
        "/api/v1/account/orders",
        params={"limit": 2, "cursor": payload["next_cursor"]},
        cookies=_session(account),
    )
    assert second_page.status_code == 200, second_page.text
    assert [item["id"] for item in second_page.json()["items"]] == ["order-2", "order-1"]
    assert second_page.json()["next_cursor"] is None

    over_limit = client.get(
        "/api/v1/account/orders", params={"limit": 500}, cookies=_session(account),
    )
    assert over_limit.status_code == 422, over_limit.text


def test_invite_mode_blocks_self_serve_registration(client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_BUYER_REGISTRATION", "invite")
    response = client.post("/api/v1/auth/register", json={
        "email": "invite-only@example.invalid",
        "password": PASSWORD,
        "org_name": "Invite Org",
    })
    assert response.status_code == 403, response.text
    assert response.json()["code"] == "REGISTRATION_INVITE_ONLY"


def test_unverified_email_is_blocked_only_for_business_writes(client, monkeypatch):
    """生产策略：可查账户/补发验证/退出，但不能改资料或产生交易副作用。"""
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "true")
    account = _register(client, "unverified-write@example.invalid", "Unverified Org")
    cookies = _session(account)
    csrf = {"X-CSRF-Token": account["session"]["csrf_token"]}

    overview = client.get("/api/v1/me/overview", cookies=cookies)
    assert overview.status_code == 200, overview.text

    blocked = client.patch(
        "/api/v1/auth/me/profile", json={"display_name": "未验证用户"},
        cookies=cookies, headers=csrf,
    )
    assert blocked.status_code == 403, blocked.text
    assert blocked.json()["code"] == "EMAIL_NOT_VERIFIED"

    # 补发验证属于自助白名单；注册时那封仍在 60 秒冷却内，返回 429 而不是 403，
    # 证明请求已穿过邮箱验证闸门。
    resend = client.post("/api/v1/auth/send-verification", cookies=cookies, headers=csrf)
    assert resend.status_code == 429, resend.text
    assert resend.json()["code"] == "EMAIL_RATE_LIMITED"

    with _conn(client) as connection:
        connection.execute(
            "UPDATE mt_users SET email_verified_at_ms=1 WHERE id=?", (account["user"]["id"],),
        )
        connection.commit()
    allowed = client.patch(
        "/api/v1/auth/me/profile", json={"display_name": "已验证用户"},
        cookies=cookies, headers=csrf,
    )
    assert allowed.status_code == 200, allowed.text
    assert allowed.json()["user"]["display_name"] == "已验证用户"


class _FakeSMTP:
    instances = []

    def __init__(self, host, port, timeout):
        self.host, self.port, self.timeout = host, port, timeout
        self.calls = []
        self.__class__.instances.append(self)

    def __enter__(self):
        return self

    def __exit__(self, *exc):
        return False

    def starttls(self):
        self.calls.append("starttls")

    def login(self, username, password):
        self.calls.append("login")

    def send_message(self, message):
        self.calls.append("send")


def test_smtp_465_uses_implicit_ssl_without_starttls(monkeypatch):
    from app.config import mail_settings
    from app.multitenant import auth as auth_module

    monkeypatch.setenv("MT_MAIL_MODE", "smtp")
    monkeypatch.setenv("SMTP_HOST", "smtp.exmail.qq.com")
    monkeypatch.setenv("SMTP_PORT", "465")
    monkeypatch.setenv("SMTP_FROM", "admin@example.invalid")
    settings = mail_settings()
    assert settings["smtp"]["security"] == "ssl"
    assert settings["smtp"]["starttls"] is False

    created = []

    class FakeSSL(_FakeSMTP):
        def __init__(self, *args, **kwargs):
            super().__init__(*args, **kwargs)
            created.append(("ssl", self))

    class FakePlain(_FakeSMTP):
        def __init__(self, *args, **kwargs):
            super().__init__(*args, **kwargs)
            created.append(("plain", self))

    monkeypatch.setattr(auth_module.smtplib, "SMTP_SSL", FakeSSL)
    monkeypatch.setattr(auth_module.smtplib, "SMTP", FakePlain)
    with auth_module._open_smtp(settings["smtp"]) as smtp:
        assert isinstance(smtp, FakeSSL)
        smtp.starttls() if settings["smtp"]["starttls"] else None
    assert [kind for kind, _ in created] == ["ssl"]


def test_smtp_587_uses_starttls(monkeypatch):
    from app.config import mail_settings

    monkeypatch.setenv("SMTP_PORT", "587")
    monkeypatch.delenv("SMTP_SECURITY", raising=False)
    settings = mail_settings()["smtp"]
    assert settings["security"] == "starttls"
    assert settings["starttls"] is True


def test_production_sandbox_mail_never_returns_debug_token(client, monkeypatch):
    """生产 sandbox 不得把验证/找回链接放进响应，否则等于绕过邮箱所有权。"""
    monkeypatch.setenv("MARGUERITE_ENV", "production")
    response = client.post("/api/v1/auth/register", json={
        "email": "sandbox-prod@example.invalid",
        "password": PASSWORD,
        "org_name": "Sandbox Prod",
        "agreements": _agreements(client),
    })
    assert response.status_code == 201, response.text
    delivery = response.json()["delivery"]
    assert delivery["mode"] == "sandbox"
    assert "debug_url" not in delivery
    assert "不返回验证链接" in delivery["warning"]

    recovery = client.post(
        "/api/v1/auth/password/forgot", json={"email": "sandbox-prod@example.invalid"},
    )
    assert recovery.status_code == 200, recovery.text
    assert "debug_url" not in recovery.json()["delivery"]
