"""统一管理员入口的两因子门禁。

覆盖：页面级 404 + 审计、口令只发 pending、pending 不能读后台 API、
168 位密钥验证、owner 创建管理员/轮换密钥、operator 不能管理管理员。
"""
from __future__ import annotations

from contextlib import closing
import sqlite3
import uuid

from fastapi.testclient import TestClient

from app.auth import ADMIN_KEY_LENGTH


def _db(client: TestClient) -> str:
    return client.app.state.settings.database_url.removeprefix("sqlite:///")


def _front_login(client: TestClient, email: str = "admin@gxggm.com", password: str = "front-password-123") -> dict:
    """建立前台账户会话；管理员入口要求先完成这一步。"""
    from app.multitenant.auth import AuthService
    from app.multitenant.db import Database

    settings = client.app.state.settings
    database = Database(settings.database_url, busy_timeout_ms=5_000)
    try:
        result = AuthService(
            database, privacy_salt=settings.privacy_salt, mail_mode="sandbox"
        ).register(
            email=email, password=password, org_name="Admin Front", device_name="pytest",
            client_ip="testclient", base_url="http://testserver", agreements=None,
        )
    finally:
        database.close()
    client.cookies.set("marguerite_mt_access", result["session"]["access_token"], path="/")
    return result


def _login_pending(client: TestClient, username: str = "owner", password: str = "test-password") -> dict:
    response = client.post("/api/admin/login", json={"username": username, "password": password})
    assert response.status_code == 200, response.text
    return response.json()


def test_key_file_parser_accepts_the_generated_file_format():
    from app.auth import admin_key_file_text, generate_admin_key, normalize_admin_key

    key = generate_admin_key()
    assert len(key) == ADMIN_KEY_LENGTH
    text = admin_key_file_text("owner", "owner", key)
    assert normalize_admin_key(text) == key


def _verify(client: TestClient, pending: dict, key: str | None = None) -> dict:
    response = client.post(
        "/api/admin/login/key",
        json={"key": key if key is not None else client.app.state.test_admin_key},
        headers={"X-Admin-CSRF": pending["csrf_token"]},
    )
    assert response.status_code == 200, response.text
    return response.json()


def test_console_surfaces_are_404_without_session_and_are_audited(client: TestClient):
    # 登录页本身也不是公开页：必须先有前台账户会话。
    assert client.get("/admin/login").status_code == 404
    assert client.get("/admin/login.html").status_code == 404
    for path in ("/admin/", "/eco-admin/", "/market-admin/", "/store-admin/", "/gateway/"):
        response = client.get(path, follow_redirects=False)
        assert response.status_code == 404, (path, response.status_code)
        assert "Not Found" in response.text
    assert client.get("/admin/key").status_code == 404

    with closing(sqlite3.connect(_db(client))) as connection:
        denied = connection.execute(
            "SELECT COUNT(*) FROM admin_audit WHERE action='admin.surface.denied' AND result='denied'"
        ).fetchone()[0]
        reasons = [row[0] for row in connection.execute(
            "SELECT detail FROM admin_audit WHERE action='admin.surface.denied'"
        ).fetchall()]
    assert denied >= 7
    assert any("admin_login_without_front_account" in item for item in reasons)


def test_admin_login_page_requires_bound_front_account(client: TestClient):
    assert client.get("/admin/login").status_code == 404
    client.app.state.settings.admin_email = "admin@gxggm.com"

    _front_login(client, email="other@example.invalid")
    assert client.get("/admin/login").status_code == 404

    _front_login(client, email="admin@gxggm.com")
    assert client.get("/admin/login").status_code == 200
    assert client.get("/admin/login.html").status_code == 200


def test_private_admin_entry_only_for_bound_account(client: TestClient):
    """admin_entry 是管理员指路提示，不是权限信号：普通/匿名响应里不得出现。"""
    anonymous = client.get("/api/v1/auth/session").json()
    assert "admin_entry" not in anonymous

    client.app.state.settings.admin_email = "admin@gxggm.com"
    _front_login(client, email="other@example.invalid")
    ordinary = client.get("/api/v1/auth/session").json()
    assert ordinary["authenticated"] is True
    assert "admin_entry" not in ordinary
    assert "is_admin" not in ordinary["user"]

    me_ordinary = client.get("/api/v1/auth/me").json()
    assert "admin_entry" not in me_ordinary

    _front_login(client, email="admin@gxggm.com")
    matched = client.get("/api/v1/auth/session").json()
    assert matched["admin_entry"] == "/admin/login"
    assert client.get("/api/v1/auth/me").json()["admin_entry"] == "/admin/login"

    # 未绑定 ADMIN_EMAIL 时即使是已登录账户也不给提示（避免任意账户被当成管理员）。
    client.app.state.settings.admin_email = ""
    assert "admin_entry" not in client.get("/api/v1/auth/session").json()


def test_public_site_has_no_admin_entry_or_link():
    """前台任何公开页面都不得暴露后台入口（旧 website/admin 目录除外，它不被公开导航引用）。"""
    from pathlib import Path

    website = Path(__file__).resolve().parents[2] / "website"
    assert website.is_dir(), website
    offenders = []
    for path in website.rglob("*"):
        if not path.is_file() or path.suffix.lower() not in {".html", ".js", ".xml", ".txt", ".json"}:
            continue
        rel = path.relative_to(website).as_posix()
        if rel.startswith("admin/"):
            # docstring 已声明「旧 website/admin 目录除外」：后台页自身带「运营后台」字样是
            # 它自己的导航标题，不是前台页面向外暴露后台入口；且 nginx 把 /admin 整段代理
            # 到后端，公开导航不引用它。原先这里写的是 pass（空操作），与声明不一致。
            continue
        if rel.startswith("account/"):
            # account/ 是旧静态占位页目录；其中同样不允许出现后台链接，继续检查。
            pass
        text = path.read_text(encoding="utf-8", errors="replace")
        if 'href="/admin' in text or "href='/admin" in text or "运营后台" in text:
            offenders.append(rel)
    assert offenders == [], f"公开页面仍暴露后台入口: {offenders}"


def test_admin_password_api_requires_bound_front_account(client: TestClient):
    client.app.state.settings.admin_email = "admin@gxggm.com"
    denied = client.post("/api/admin/login", json={"username": "owner", "password": "test-password"})
    assert denied.status_code == 401
    assert denied.json()["code"] == "FRONT_ACCOUNT_REQUIRED"

    _front_login(client, email="other@example.invalid")
    assert client.post(
        "/api/admin/login", json={"username": "owner", "password": "test-password"}
    ).status_code == 401

    _front_login(client, email="admin@gxggm.com")
    assert client.post(
        "/api/admin/login", json={"username": "owner", "password": "test-password"}
    ).status_code == 200


def test_password_is_only_first_factor(client: TestClient):
    assert client.get("/api/admin/session").status_code == 401
    pending = _login_pending(client)
    assert pending["authenticated"] is False
    assert pending["mfa_required"] is True
    assert pending["next"] == "/admin/key"

    redirect = client.get("/admin/", follow_redirects=False)
    assert redirect.status_code == 303
    assert redirect.headers["location"] == "/admin/key"
    assert client.get("/admin/key").status_code == 200

    session = client.get("/api/admin/session")
    assert session.status_code == 401
    assert session.json()["code"] == "MFA_REQUIRED"
    assert client.get("/api/admin/admin-users").status_code == 401
    assert client.get("/eco-admin/").status_code == 404
    with closing(sqlite3.connect(_db(client))) as connection:
        reasons = [row[0] for row in connection.execute(
            "SELECT detail FROM admin_audit WHERE action='admin.surface.denied'"
        ).fetchall()]
    assert any("admin_api_pending_mfa" in item for item in reasons)
    assert any("admin_api_without_session" in item for item in reasons)


def test_wrong_key_is_rate_limited(client: TestClient):
    pending = _login_pending(client)
    wrong = "W" * ADMIN_KEY_LENGTH
    for _ in range(6):
        response = client.post(
            "/api/admin/login/key", json={"key": wrong},
            headers={"X-Admin-CSRF": pending["csrf_token"]},
        )
        assert response.status_code == 401, response.text
    limited = client.post(
        "/api/admin/login/key", json={"key": client.app.state.test_admin_key},
        headers={"X-Admin-CSRF": pending["csrf_token"]},
    )
    assert limited.status_code == 429
    assert limited.json()["code"] == "ADMIN_KEY_RATE_LIMITED"


def test_correct_key_unlocks_console_and_owner_can_issue_and_rotate(client: TestClient):
    pending = _login_pending(client)
    verified = _verify(client, pending)
    assert verified["mfa_verified"] is True
    assert verified["admin_role"] == "owner"
    assert client.get("/admin/").status_code == 200
    assert client.get("/eco-admin/").status_code == 200
    for legacy, target in (
        ("/eco-admin/", "/admin/?view=eco"),
        ("/market-admin/", "/admin/?view=eco"),
        ("/store-admin/", "/admin/?view=plans"),
        ("/gateway/", "/admin/?view=models"),
    ):
        redirect = client.get(legacy, follow_redirects=False)
        assert redirect.status_code == 303, (legacy, redirect.status_code)
        assert redirect.headers["location"] == target
    nested = client.get("/eco-admin/index.html", follow_redirects=False)
    assert nested.status_code == 303
    assert nested.headers["location"] == "/admin/?view=eco"

    username = "ops-" + uuid.uuid4().hex[:8]
    created = client.post(
        "/api/admin/admin-users",
        headers={"X-Admin-CSRF": verified["csrf_token"]},
        json={"username": username, "password": "operator-password-123", "role": "operator"},
    )
    assert created.status_code == 201, created.text
    body = created.json()
    assert len(body["key"]) == ADMIN_KEY_LENGTH
    assert body["key"] in body["key_file"]
    assert body["username"] == username
    assert body["key_fingerprint"]

    # 服务端只保存 PBKDF2 哈希，数据库里不能出现明文密钥。
    with closing(sqlite3.connect(_db(client))) as connection:
        row = connection.execute(
            "SELECT key_hash, key_fingerprint FROM admin_users WHERE username=?", (username,)
        ).fetchone()
    assert row is not None
    assert body["key"] not in row[0]
    assert row[1] == body["key_fingerprint"]
    assert row[0].startswith("pbkdf2_sha256$")

    # 新管理员用口令 + 自己的密钥登录；operator 不能管理管理员账号。
    client.post("/api/admin/logout", headers={"X-Admin-CSRF": verified["csrf_token"]})
    operator_pending = _login_pending(client, username, "operator-password-123")
    operator_verified = _verify(client, operator_pending, body["key"])
    assert operator_verified["admin_role"] == "operator"
    assert client.get("/api/admin/session").json()["mfa_verified"] is True
    assert client.get("/api/admin/admin-users").status_code == 403

    # 超管重新登录并轮换该管理员密钥；旧密钥立即失效。
    owner_pending = _login_pending(client)
    owner_verified = _verify(client, owner_pending)
    rotated = client.post(
        f"/api/admin/admin-users/{body['user']['id']}/rotate-key",
        headers={"X-Admin-CSRF": owner_verified["csrf_token"]},
    )
    assert rotated.status_code == 200, rotated.text
    new_key = rotated.json()["key"]
    assert len(new_key) == ADMIN_KEY_LENGTH
    assert new_key != body["key"]

    client.post("/api/admin/logout", headers={"X-Admin-CSRF": owner_verified["csrf_token"]})
    old_pending = _login_pending(client, username, "operator-password-123")
    old_key = client.post(
        "/api/admin/login/key", json={"key": body["key"]},
        headers={"X-Admin-CSRF": old_pending["csrf_token"]},
    )
    assert old_key.status_code == 401
    assert old_key.json()["code"] == "ADMIN_KEY_INVALID"

    new_pending = _login_pending(client, username, "operator-password-123")
    assert _verify(client, new_pending, new_key)["mfa_verified"] is True


def test_owner_username_can_be_configured(client: TestClient):
    from app.auth import ensure_owner, hash_password

    settings = client.app.state.settings
    settings.admin_username = "KLJyouth"
    settings.admin_password_hash = hash_password("configured-password-123")
    ensure_owner(settings)

    pending = _login_pending(client, "KLJyouth", "configured-password-123")
    assert pending["mfa_required"] is True
    assert pending["username"] == "KLJyouth"
    # 改名后旧用户名不再能用同一个口令登录。
    assert client.post(
        "/api/admin/login", json={"username": "owner", "password": "configured-password-123"}
    ).status_code == 401


def test_account_nav_assets_are_public_but_ops_stays_locked(client: TestClient):
    # 个人中心与后台共用目录导航；资源可公开加载，但运营分组必须由前端锁住。
    for path in ("/admin/console-nav.js", "/admin/console-nav.css", "/admin/console-atlas.css"):
        assert client.get(path).status_code == 200, path
    script = client.get("/admin/console-nav.js").text
    assert "mgc-ops-locked" in script
    assert "/api/admin/login/status" in script


def test_bearer_token_cannot_open_console_pages(client: TestClient):
    headers = {"Authorization": "Bearer test-admin-token"}
    assert client.get("/admin/", headers=headers, follow_redirects=False).status_code == 404
    assert client.get("/eco-admin/", headers=headers, follow_redirects=False).status_code == 404
