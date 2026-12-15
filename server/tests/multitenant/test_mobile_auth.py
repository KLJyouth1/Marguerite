from __future__ import annotations

import logging
from contextlib import closing

from app.db import connect
from app.auth import hash_password
from app.license_service import new_access_token

PASSWORD = "correct horse battery"
LICENSE_PASSWORD = "license-password-123"
CREATED_AT = "2026-12-05T00:00:00+08:00"


def _assert_status(response, expected: int) -> None:
    # 不在断言消息里放 response.text：成功响应含 access/refresh/entitlement，
    # 避免测试失败输出泄露完整令牌。
    assert response.status_code == expected


def _conn(client):
    return closing(connect(client.app.state.settings.database_url))


def _register(client, email: str, org_name: str = "Mobile Org") -> dict:
    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    response = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": org_name,
        "device_name": "pytest-mobile", "agreements": agreements,
    })
    _assert_status(response, 201)
    # 注册响应会写 Web Cookie；移动用例从干净的 Cookie jar 开始。
    client.cookies.clear()
    return response.json()


def _login(client, email: str, *, password: str = PASSWORD, path: str = "/api/v1/auth/mobile/login"):
    response = client.post(path, json={
        "email": email, "password": password, "device_name": "Android pytest",
    })
    return response


def _org_id(account: dict) -> str:
    return account["memberships"][0]["org_id"]


def _mobile_login(client, email: str, *, password: str = PASSWORD) -> dict:
    response = _login(client, email, password=password)
    _assert_status(response, 200)
    assert not response.headers.get_list("set-cookie")
    assert response.headers.get("cache-control") == "no-store"
    body = response.json()
    assert body["token_type"] == "Bearer"
    assert body["expires_in"] == 1800
    assert body["access_token"] and len(body["access_token"]) >= 32
    assert body["refresh_token"] and len(body["refresh_token"]) >= 32
    assert body["access_expires_at_ms"] > 0
    assert body["refresh_expires_at_ms"] > body["access_expires_at_ms"]
    assert "csrf_token" not in body and "session" not in body
    return body


def _headers(token: str) -> dict[str, str]:
    return {"Authorization": f"Bearer {token}"}


def _execute(client, sql: str, params=()) -> None:
    with _conn(client) as connection:
        connection.execute(sql, params)
        connection.commit()


def _one(client, sql: str, params=()):
    with _conn(client) as connection:
        return connection.execute(sql, params).fetchone()


def _create_license_user(client, email: str, *, license_user_id: str = "lu-mobile") -> str:
    with _conn(client) as connection:
        connection.execute(
            "INSERT INTO license_users (id,email,password_hash,created_at) VALUES (?,?,?,?)",
            (license_user_id, email, hash_password(LICENSE_PASSWORD), CREATED_AT),
        )
        connection.execute(
            "INSERT INTO licenses (id,user_id,tier_id,activated_at,source) VALUES (?,?,?,?,'manual')",
            (f"lic-{license_user_id}", license_user_id, "personal_commercial", CREATED_AT),
        )
        connection.commit()
    return license_user_id


def _activation_token(client, license_user_id: str) -> str:
    with _conn(client) as connection:
        raw = new_access_token(connection, license_user_id)
        connection.commit()
    return raw


def test_secret_inputs_are_hidden_from_model_repr():
    from app.license_api import MobileLicenseLinkInput
    from app.multitenant.api import LoginInput, RefreshInput

    login = LoginInput(email="secret@example.invalid", password=PASSWORD)
    refresh = RefreshInput(refresh_token="secret-refresh-value", client="mobile")
    link = MobileLicenseLinkInput(
        license_password=LICENSE_PASSWORD, activation_token=None,
    )
    assert PASSWORD not in repr(login)
    assert "secret-refresh-value" not in repr(refresh)
    assert LICENSE_PASSWORD not in repr(link)


def test_mobile_login_bearer_access_and_explicit_client_switch(mt_client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "false")
    account = _register(mt_client, "mobile-login@example.invalid")
    tokens = _mobile_login(mt_client, account["user"]["email"])

    me = mt_client.get("/api/v1/auth/me", headers=_headers(tokens["access_token"]))
    _assert_status(me, 200)
    assert me.json()["user"]["id"] == account["user"]["id"]
    assert me.json()["auth_source"] == "bearer"

    # Bearer 写请求免 CSRF，但仍经过邮箱验证策略；本用例已关闭该策略。
    profile = mt_client.patch(
        "/api/v1/auth/me/profile", headers=_headers(tokens["access_token"]),
        json={"display_name": "Android User"},
    )
    _assert_status(profile, 200)

    # 同一登录服务的显式 client=mobile 开关返回相同令牌契约，不写 Cookie。
    response = mt_client.post("/api/v1/auth/login", json={
        "email": account["user"]["email"], "password": PASSWORD, "client": "mobile",
    })
    _assert_status(response, 200)
    assert not response.headers.get_list("set-cookie")
    assert response.json()["access_token"] and response.json()["refresh_token"]


def test_web_login_and_refresh_keep_cookie_and_csrf_contract(mt_client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "false")
    account = _register(mt_client, "web-unchanged@example.invalid")
    response = mt_client.post("/api/v1/auth/login", json={
        "email": account["user"]["email"], "password": PASSWORD,
    })
    _assert_status(response, 200)
    body = response.json()
    assert "access_token" not in body and "refresh_token" not in body
    assert "csrf_token" in body
    cookie_names = {cookie.name for cookie in mt_client.cookies.jar}
    assert {"marguerite_mt_access", "marguerite_mt_refresh"} <= cookie_names

    no_body = mt_client.post("/api/v1/auth/refresh")
    _assert_status(no_body, 200)
    refreshed = mt_client.post("/api/v1/auth/refresh", json={})
    _assert_status(refreshed, 200)
    refreshed_body = refreshed.json()
    assert "access_token" not in refreshed_body and "refresh_token" not in refreshed_body
    assert refreshed_body["csrf_token"]

    # Web Cookie 写操作仍必须携带 CSRF；Bearer 分支不受影响已在上一用例验证。
    denied = mt_client.patch(
        "/api/v1/auth/me/profile", json={"display_name": "No CSRF"},
    )
    _assert_status(denied, 403)
    assert denied.json()["code"] == "CSRF_REQUIRED"
    wrong_scheme = mt_client.patch(
        "/api/v1/auth/me/profile", json={"display_name": "Wrong Scheme"},
        headers={"Authorization": "Basic not-a-bearer-token"},
    )
    _assert_status(wrong_scheme, 403)
    assert wrong_scheme.json()["code"] == "CSRF_REQUIRED"
    allowed = mt_client.patch(
        "/api/v1/auth/me/profile", json={"display_name": "Web CSRF"},
        headers={"X-CSRF-Token": refreshed_body["csrf_token"]},
    )
    _assert_status(allowed, 200)


def test_mobile_wrong_password_and_rate_limit_have_no_token_body(mt_client, caplog):
    caplog.set_level(logging.INFO)
    account = _register(mt_client, "mobile-lock@example.invalid")
    for _ in range(5):
        response = _login(mt_client, account["user"]["email"], password="wrong-password")
        _assert_status(response, 401)
        assert response.json()["code"] == "UNAUTHORIZED"
        assert "access_token" not in response.json()
        assert not response.headers.get_list("set-cookie")

    locked = _login(mt_client, account["user"]["email"])
    _assert_status(locked, 429)
    assert locked.json()["code"] == "LOGIN_RATE_LIMITED"
    assert PASSWORD not in caplog.text and "wrong-password" not in caplog.text


def test_mobile_unverified_email_can_read_resend_and_logout_but_not_write(mt_client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "true")
    account = _register(mt_client, "mobile-unverified@example.invalid")
    tokens = _mobile_login(mt_client, account["user"]["email"])
    headers = _headers(tokens["access_token"])

    _assert_status(mt_client.get("/api/v1/auth/me", headers=headers), 200)
    blocked = mt_client.patch(
        "/api/v1/auth/me/profile", headers=headers, json={"display_name": "未验证"},
    )
    _assert_status(blocked, 403)
    assert blocked.json()["code"] == "EMAIL_NOT_VERIFIED"

    # 退出属于自助白名单，未验证用户也必须能吊销当前移动会话。
    logout = mt_client.post("/api/v1/auth/mobile/logout", headers=headers)
    _assert_status(logout, 200)
    _assert_status(mt_client.get("/api/v1/auth/me", headers=headers), 401)


def test_mobile_refresh_rotation_replay_access_expiry_and_logout(mt_client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "false")
    account = _register(mt_client, "mobile-rotate@example.invalid")
    tokens = _mobile_login(mt_client, account["user"]["email"])

    # 只让 access 过期，refresh 仍有效：401 后可单次刷新并恢复访问。
    _execute(
        mt_client,
        "UPDATE mt_sessions SET access_expires_at_ms=1 WHERE user_id=?",
        (account["user"]["id"],),
    )
    _assert_status(mt_client.get("/api/v1/auth/me", headers=_headers(tokens["access_token"])), 401)

    refreshed = mt_client.post(
        "/api/v1/auth/mobile/refresh", json={"refresh_token": tokens["refresh_token"]},
    )
    _assert_status(refreshed, 200)
    assert not refreshed.headers.get_list("set-cookie")
    rotated = refreshed.json()
    assert rotated["refresh_token"] != tokens["refresh_token"]
    assert rotated["access_token"] != tokens["access_token"]

    replay = mt_client.post(
        "/api/v1/auth/mobile/refresh", json={"refresh_token": tokens["refresh_token"]},
    )
    _assert_status(replay, 401)
    assert replay.json()["code"] == "UNAUTHORIZED"
    _assert_status(mt_client.get("/api/v1/auth/me", headers=_headers(tokens["access_token"])), 401)
    _assert_status(mt_client.get("/api/v1/auth/me", headers=_headers(rotated["access_token"])), 200)

    logout = mt_client.post(
        "/api/v1/auth/mobile/logout", headers=_headers(rotated["access_token"]),
    )
    _assert_status(logout, 200)
    revoked = mt_client.post(
        "/api/v1/auth/mobile/refresh", json={"refresh_token": rotated["refresh_token"]},
    )
    _assert_status(revoked, 401)
    _assert_status(mt_client.get("/api/v1/auth/me", headers=_headers(rotated["access_token"])), 401)


def test_mobile_revoke_is_user_scoped_and_disabled_user_refresh_rejected(mt_client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "false")
    first = _register(mt_client, "mobile-scope-a@example.invalid", "Scope A")
    second = _register(mt_client, "mobile-scope-b@example.invalid", "Scope B")
    first_tokens = _mobile_login(mt_client, first["user"]["email"])
    second_tokens = _mobile_login(mt_client, second["user"]["email"])

    sessions = mt_client.get("/api/v1/auth/sessions", headers=_headers(first_tokens["access_token"]))
    _assert_status(sessions, 200)
    first_session_id = sessions.json()[0]["id"]
    cross = mt_client.delete(
        f"/api/v1/auth/sessions/{first_session_id}",
        headers=_headers(second_tokens["access_token"]),
    )
    _assert_status(cross, 404)
    assert cross.json()["code"] == "SESSION_NOT_FOUND"
    _assert_status(
        mt_client.get("/api/v1/auth/me", headers=_headers(first_tokens["access_token"])), 200,
    )

    _execute(mt_client, "UPDATE mt_users SET status='disabled' WHERE id=?", (first["user"]["id"],))
    _assert_status(
        mt_client.get("/api/v1/auth/me", headers=_headers(first_tokens["access_token"])), 401,
    )
    disabled_refresh = mt_client.post(
        "/api/v1/auth/mobile/refresh", json={"refresh_token": first_tokens["refresh_token"]},
    )
    _assert_status(disabled_refresh, 401)
    assert disabled_refresh.json()["code"] == "UNAUTHORIZED"


def test_mobile_suspended_org_only_blocks_explicit_mobile_sessions(mt_client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "false")
    account = _register(mt_client, "mobile-org@example.invalid")
    tokens = _mobile_login(mt_client, account["user"]["email"])
    _execute(mt_client, "UPDATE mt_orgs SET status='suspended' WHERE id=?", (_org_id(account),))

    refreshed = mt_client.post(
        "/api/v1/auth/mobile/refresh", json={"refresh_token": tokens["refresh_token"]},
    )
    _assert_status(refreshed, 403)
    assert refreshed.json()["code"] == "ORG_SUSPENDED"
    relogin = _login(mt_client, account["user"]["email"])
    _assert_status(relogin, 403)
    assert relogin.json()["code"] == "ORG_SUSPENDED"

    # 已签发 access 不被额外全局封禁，但具体组织资源仍由 require_membership 拒绝。
    resource = mt_client.get(
        f"/api/v1/orgs/{_org_id(account)}/entitlements",
        headers=_headers(tokens["access_token"]),
    )
    _assert_status(resource, 404)
    assert resource.json()["code"] == "ORG_NOT_FOUND"

    # 既有 Web 登录/刷新不在本任务中改变。
    web = mt_client.post("/api/v1/auth/login", json={
        "email": account["user"]["email"], "password": PASSWORD,
    })
    _assert_status(web, 200)
    web_refresh = mt_client.post("/api/v1/auth/refresh")
    _assert_status(web_refresh, 200)


def test_mobile_entitlement_links_unique_history_idempotently(mt_client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "false")
    email = "mobile-history@example.invalid"
    account = _register(mt_client, email)
    license_user_id = _create_license_user(mt_client, email)
    tokens = _mobile_login(mt_client, email)
    headers = _headers(tokens["access_token"])

    entitlement = mt_client.get("/api/license/mobile/entitlement", headers=headers)
    _assert_status(entitlement, 200)
    body = entitlement.json()
    assert body["ok"] is True and body["models_catalog"]
    assert body["membership"]["user_id"] == account["user"]["id"]
    assert body["membership"]["orgs"][0]["org_id"] == _org_id(account)

    linked = mt_client.post("/api/license/mobile/link", headers=headers, json={})
    _assert_status(linked, 200)
    assert linked.json()["linked"] is True
    assert linked.json()["license_user_id"] == license_user_id
    assert linked.json()["mt_user_id"] == account["user"]["id"]
    assert linked.json()["org_id"] == _org_id(account)

    row = _one(
        mt_client, "SELECT mt_user_id,mt_org_id FROM license_users WHERE id=?", (license_user_id,),
    )
    assert row["mt_user_id"] == account["user"]["id"]
    assert row["mt_org_id"] == _org_id(account)
    count = _one(
        mt_client, "SELECT COUNT(*) AS n FROM license_users WHERE email=?", (email,),
    )
    assert count["n"] == 1, "重复绑定不得新建孤立 license 用户"

    catalog = mt_client.get("/api/license/mobile/models/catalog", headers=headers)
    _assert_status(catalog, 200)
    assert catalog.json()["tier_id"] == "personal_commercial"
    assert catalog.json()["models_catalog"]


def test_mobile_unverified_history_requires_activation_proof(mt_client, monkeypatch, caplog):
    caplog.set_level(logging.INFO)
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "true")
    email = "mobile-proof@example.invalid"
    account = _register(mt_client, email)
    license_user_id = _create_license_user(mt_client, email)
    activation_token = _activation_token(mt_client, license_user_id)
    tokens = _mobile_login(mt_client, email)
    headers = _headers(tokens["access_token"])

    required = mt_client.get("/api/license/mobile/entitlement", headers=headers)
    _assert_status(required, 409)
    assert required.json()["code"] == "ACCOUNT_LINK_REQUIRED"

    linked = mt_client.post("/api/license/mobile/link", headers=headers, json={
        "activation_token": activation_token,
    })
    _assert_status(linked, 200)
    assert linked.json()["mt_user_id"] == account["user"]["id"]
    assert linked.json()["org_id"] == _org_id(account)
    assert activation_token not in caplog.text and LICENSE_PASSWORD not in caplog.text
    assert tokens["access_token"] not in caplog.text
    assert tokens["refresh_token"] not in caplog.text

    entitlement = mt_client.get("/api/license/mobile/entitlement", headers=headers)
    _assert_status(entitlement, 200)


def test_mobile_unverified_history_accepts_license_password_proof(mt_client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "true")
    email = "mobile-password-proof@example.invalid"
    account = _register(mt_client, email)
    _create_license_user(mt_client, email, license_user_id="lu-password-proof")
    tokens = _mobile_login(mt_client, email)
    headers = _headers(tokens["access_token"])

    wrong = mt_client.post("/api/license/mobile/link", headers=headers, json={
        "license_password": "wrong-license-password",
    })
    _assert_status(wrong, 401)
    assert wrong.json()["code"] == "UNAUTHORIZED"

    linked = mt_client.post("/api/license/mobile/link", headers=headers, json={
        "license_password": LICENSE_PASSWORD,
    })
    _assert_status(linked, 200)
    assert linked.json()["mt_user_id"] == account["user"]["id"]
    assert linked.json()["org_id"] == _org_id(account)


def test_mobile_binding_rejects_cross_user_token_and_existing_other_mt_user(mt_client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "false")
    first = _register(mt_client, "mobile-cross-a@example.invalid", "Cross A")
    second = _register(mt_client, "mobile-cross-b@example.invalid", "Cross B")
    first_license = _create_license_user(mt_client, first["user"]["email"], license_user_id="lu-cross-a")
    first_activation = _activation_token(mt_client, first_license)
    second_tokens = _mobile_login(mt_client, second["user"]["email"])
    second_headers = _headers(second_tokens["access_token"])

    foreign_proof = mt_client.post("/api/license/mobile/link", headers=second_headers, json={
        "activation_token": first_activation,
    })
    _assert_status(foreign_proof, 403)
    assert foreign_proof.json()["code"] == "IDENTITY_EMAIL_MISMATCH"

    second_license = _create_license_user(
        mt_client, second["user"]["email"], license_user_id="lu-cross-b",
    )
    _execute(
        mt_client,
        "UPDATE license_users SET mt_user_id=?,mt_org_id=? WHERE id=?",
        (first["user"]["id"], _org_id(first), second_license),
    )
    conflict = mt_client.get("/api/license/mobile/entitlement", headers=second_headers)
    _assert_status(conflict, 403)
    assert conflict.json()["code"] == "LICENSE_IDENTITY_CONFLICT"


def test_mobile_email_identity_bound_to_other_mt_user_is_not_overwritten(mt_client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "false")
    first = _register(mt_client, "mobile-identity-owner@example.invalid", "Identity Owner")
    # mt_users.email 唯一，无法注册第二个同邮箱账号。构造历史异常：另一个
    # mt 用户持有不同邮箱，但 buyer_identity 的同邮箱行错误指向它。
    other = _register(mt_client, "mobile-identity-other@example.invalid", "Other")
    email = first["user"]["email"]
    _execute(
        mt_client, "UPDATE buyer_identity SET mt_user_id=?,mt_org_id=? WHERE email=?",
        (other["user"]["id"], _org_id(other), email),
    )
    _create_license_user(mt_client, email, license_user_id="lu-identity-conflict")
    tokens = _mobile_login(mt_client, email)
    response = mt_client.get(
        "/api/license/mobile/entitlement", headers=_headers(tokens["access_token"]),
    )
    _assert_status(response, 403)
    assert response.json()["code"] == "LICENSE_IDENTITY_CONFLICT"
    identity = _one(mt_client, "SELECT mt_user_id FROM buyer_identity WHERE email=?", (email,))
    assert identity["mt_user_id"] == other["user"]["id"]
    license_row = _one(
        mt_client, "SELECT mt_user_id FROM license_users WHERE id='lu-identity-conflict'",
    )
    assert license_row["mt_user_id"] is None


def test_mobile_entitlement_without_history_provisions_only_linked_account(mt_client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "false")
    account = _register(mt_client, "mobile-new-license@example.invalid")
    tokens = _mobile_login(mt_client, account["user"]["email"])
    headers = _headers(tokens["access_token"])

    _assert_status(mt_client.get("/api/license/mobile/entitlement", headers=headers), 200)
    row = _one(
        mt_client,
        "SELECT id,email,mt_user_id,mt_org_id FROM license_users WHERE mt_user_id=?",
        (account["user"]["id"],),
    )
    assert row["email"] == account["user"]["email"]
    assert row["mt_org_id"] == _org_id(account)

    # 重复同步必须复用同一行，不能每次登录都创建新授权。
    _assert_status(mt_client.post("/api/license/mobile/link", headers=headers, json={}), 200)
    count = _one(
        mt_client, "SELECT COUNT(*) AS n FROM license_users WHERE mt_user_id=?",
        (account["user"]["id"],),
    )
    assert count["n"] == 1


def test_mobile_refresh_expiry_and_standard_client_switch(mt_client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "false")
    account = _register(mt_client, "mobile-refresh-expiry@example.invalid")
    tokens = _mobile_login(mt_client, account["user"]["email"])
    _execute(
        mt_client,
        "UPDATE mt_sessions SET refresh_expires_at_ms=1 WHERE user_id=?",
        (account["user"]["id"],),
    )
    expired = mt_client.post(
        "/api/v1/auth/mobile/refresh", json={"refresh_token": tokens["refresh_token"]},
    )
    _assert_status(expired, 401)
    assert expired.json()["code"] == "UNAUTHORIZED"

    fresh = _mobile_login(mt_client, account["user"]["email"])
    standard = mt_client.post("/api/v1/auth/refresh", json={
        "refresh_token": fresh["refresh_token"], "client": "mobile",
    })
    _assert_status(standard, 200)
    assert not standard.headers.get_list("set-cookie")
    assert standard.json()["refresh_token"] != fresh["refresh_token"]
    missing = mt_client.post("/api/v1/auth/refresh", json={"client": "mobile"})
    _assert_status(missing, 401)
    assert missing.json()["code"] == "UNAUTHORIZED"


def test_mobile_org_selection_is_explicit_and_cannot_move_existing_license(mt_client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "false")
    email = "mobile-multi-org@example.invalid"
    account = _register(mt_client, email)
    user_id = account["user"]["id"]
    first_org = _org_id(account)
    second_org = "org-mobile-second"
    _execute(
        mt_client,
        "INSERT INTO mt_orgs(id,name,kind,status,created_at_ms,updated_at_ms) "
        "VALUES(?,?,?,'active',1,1)",
        (second_org, "Second Org", "organization"),
    )
    _execute(
        mt_client,
        "INSERT INTO mt_memberships(org_id,user_id,role,created_at_ms) VALUES(?,?,'member',1)",
        (second_org, user_id),
    )
    # 注册会把首个组织写为 buyer_identity 主组织；模拟历史身份行缺少该字段，
    # 才能构造“多组织且无法自动选择”的前提。
    _execute(mt_client, "UPDATE buyer_identity SET mt_org_id=NULL WHERE mt_user_id=?", (user_id,))
    tokens = _mobile_login(mt_client, email)
    headers = _headers(tokens["access_token"])

    ambiguous = mt_client.get("/api/license/mobile/entitlement", headers=headers)
    _assert_status(ambiguous, 409)
    assert ambiguous.json()["code"] == "ACCOUNT_LINK_REQUIRED"

    selected = mt_client.get(
        "/api/license/mobile/entitlement", headers=headers, params={"org_id": second_org},
    )
    _assert_status(selected, 200)
    assert selected.json()["membership"]["user_id"] == user_id
    linked = _one(mt_client, "SELECT mt_org_id FROM license_users WHERE mt_user_id=?", (user_id,))
    assert linked["mt_org_id"] == second_org

    mismatch = mt_client.get(
        "/api/license/mobile/entitlement", headers=headers, params={"org_id": first_org},
    )
    _assert_status(mismatch, 409)
    assert mismatch.json()["code"] == "ORG_LICENSE_MISMATCH"

    other_org = "org-mobile-foreign"
    _execute(
        mt_client,
        "INSERT INTO mt_orgs(id,name,kind,status,created_at_ms,updated_at_ms) "
        "VALUES(?,?,?,'active',1,1)",
        (other_org, "Foreign Org", "organization"),
    )
    foreign = mt_client.get(
        "/api/license/mobile/entitlement", headers=headers, params={"org_id": other_org},
    )
    _assert_status(foreign, 404)
    assert foreign.json()["code"] == "ORG_NOT_FOUND"


def test_mobile_logout_and_desktop_device_revoke_are_independent(mt_client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "false")
    email = "mobile-desktop-separation@example.invalid"
    account = _register(mt_client, email)
    license_user_id = _create_license_user(mt_client, email)
    activation_token = _activation_token(mt_client, license_user_id)
    token_row = _one(
        mt_client, "SELECT id FROM activation_tokens WHERE user_id=?", (license_user_id,),
    )
    device_id = "desktop-for-mobile-separation"
    _execute(
        mt_client,
        "INSERT INTO desktop_devices"
        "(id,user_id,org_id,license_user_id,device_name,activation_token_id,created_at_ms) "
        "VALUES(?,?,?,?,?,?,1)",
        (device_id, account["user"]["id"], _org_id(account), license_user_id,
         "pytest-desktop", token_row["id"]),
    )
    mobile = _mobile_login(mt_client, email)
    assert mt_client.post(
        "/api/v1/auth/mobile/logout", headers=_headers(mobile["access_token"]),
    ).status_code == 200

    desktop = mt_client.get("/api/license/entitlement", headers=_headers(activation_token))
    _assert_status(desktop, 200)
    device = _one(mt_client, "SELECT revoked_at_ms FROM desktop_devices WHERE id=?", (device_id,))
    activation = _one(
        mt_client, "SELECT revoked_at FROM activation_tokens WHERE id=?", (token_row["id"],),
    )
    assert device["revoked_at_ms"] is None and activation["revoked_at"] is None

    # 重新登录移动会话后显式撤销桌面设备：只撤销该桌面设备的 activation token。
    second = _mobile_login(mt_client, email)
    revoked = mt_client.delete(
        f"/api/v1/desktop/devices/{device_id}", headers=_headers(second["access_token"]),
    )
    _assert_status(revoked, 200)
    device = _one(mt_client, "SELECT revoked_at_ms FROM desktop_devices WHERE id=?", (device_id,))
    activation = _one(
        mt_client, "SELECT revoked_at FROM activation_tokens WHERE id=?", (token_row["id"],),
    )
    assert device["revoked_at_ms"] is not None and activation["revoked_at"] is not None
    _assert_status(
        mt_client.get("/api/license/entitlement", headers=_headers(activation_token)), 401,
    )


def test_mobile_and_activation_bearer_domains_remain_separate(mt_client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "false")
    email = "mobile-token-domain@example.invalid"
    _register(mt_client, email)
    license_user_id = _create_license_user(mt_client, email)
    activation_token = _activation_token(mt_client, license_user_id)
    mt_tokens = _mobile_login(mt_client, email)

    activation_on_mobile = mt_client.get(
        "/api/license/mobile/entitlement", headers=_headers(activation_token),
    )
    _assert_status(activation_on_mobile, 401)
    mt_on_legacy = mt_client.get(
        "/api/license/entitlement", headers=_headers(mt_tokens["access_token"]),
    )
    _assert_status(mt_on_legacy, 401)
    legacy = mt_client.get("/api/license/entitlement", headers=_headers(activation_token))
    _assert_status(legacy, 200)
