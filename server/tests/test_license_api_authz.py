"""license_api 路由的鉴权 / RBAC / 激活边界补测（任务#13）。

test_license.py 覆盖了激活 happy path 与令牌验签，但以下高危分支此前无测试：
* /api/license/models/catalog 的 Bearer 鉴权（缺失/无效 401、授权吊销 409）；
* /api/admin/users 的 owner/operator RBAC（operator 可读不可建）；
* 激活邀请码的邮箱不匹配 / 过期 / 吊销 / 单凭证约束；
* 口令激活的未知账号 / 停用账号 / 无授权分支；
* 改档 / 吊销 / 建号的 404 / 409 / 422 边界。

只读生产代码；断言含状态码 + 响应体 code + 必要的数据库副作用。
"""
from __future__ import annotations

from contextlib import closing

import pytest

from app.auth import hash_password
from app.db import connect
from tests.test_license import invite_for

PASSWORD = "license-api-password"


def _db(client):
    return client.app.state.gateway_db


def _site_conn(client):
    return closing(connect(client.app.state.settings.database_url))


def _create_and_activate(client, auth_headers, email="lic-api@example.invalid", tier="personal_commercial"):
    created = client.post("/api/admin/users", headers=auth_headers, json={
        "email": email, "password": PASSWORD, "tier_id": tier,
    })
    assert created.status_code == 201, created.text
    user_id = created.json()["id"]
    activated = client.post("/api/license/activate", json={"email": email, "password": PASSWORD})
    assert activated.status_code == 201, activated.text
    return user_id, activated.json()["access_token"]


# --- models/catalog 鉴权 -----------------------------------------------------

def test_models_catalog_requires_bearer(client):
    assert client.get("/api/license/models/catalog").status_code == 401
    assert client.get("/api/license/models/catalog").json()["code"] == "UNAUTHORIZED"
    bogus = client.get("/api/license/models/catalog", headers={"Authorization": "Bearer not-a-real-token"})
    assert bogus.status_code == 401
    assert bogus.json()["code"] == "UNAUTHORIZED"


def test_models_catalog_rejects_revoked_license(client, auth_headers):
    user_id, token = _create_and_activate(client, auth_headers, email="catalog-revoked@example.invalid")
    ok = client.get("/api/license/models/catalog", headers={"Authorization": f"Bearer {token}"})
    assert ok.status_code == 200, ok.text
    # 直接吊销授权但保留 access token（模拟吊销传播前的窗口）：目录必须 409。
    with _db(client).transaction() as connection:
        connection.execute("UPDATE licenses SET status='revoked' WHERE user_id=?", (user_id,))
    revoked = client.get("/api/license/models/catalog", headers={"Authorization": f"Bearer {token}"})
    assert revoked.status_code == 409, revoked.text
    assert revoked.json()["code"] == "LICENSE_REVOKED"


# --- /api/admin/users RBAC ---------------------------------------------------

def test_admin_users_operator_can_read_but_not_create(client, auth_headers):
    with _site_conn(client) as connection:
        connection.execute(
            "INSERT INTO admin_users (id, username, password_hash, admin_role, created_at, key_hash, key_fingerprint, key_issued_at) VALUES (?,?,?,?,?,?,?,?)",
            ("operator-1", "operator", hash_password("operator-password"), "operator", "2026-11-03T00:00:00+08:00", hash_password(client.app.state.test_admin_key), "test-operator-key", "2026-11-03T00:00:00+08:00"),
        )
        connection.commit()
    login = client.post("/api/admin/login", json={"username": "operator", "password": "operator-password"})
    assert login.status_code == 200, login.text
    pending = login.json()
    verified = client.post(
        "/api/admin/login/key", json={"key": client.app.state.test_admin_key},
        headers={"X-Admin-CSRF": pending["csrf_token"]},
    )
    assert verified.status_code == 200, verified.text
    csrf = {"X-Admin-CSRF": verified.json()["csrf_token"]}

    read = client.get("/api/admin/users")  # 会话 cookie，GET 无需 CSRF
    assert read.status_code == 200, read.text
    assert isinstance(read.json(), list)

    create = client.post("/api/admin/users", headers=csrf, json={
        "email": "operator-tries@example.invalid", "password": PASSWORD, "tier_id": "personal_commercial",
    })
    assert create.status_code == 403, create.text
    assert create.json()["code"] == "RBAC_FORBIDDEN"
    # operator 的越权建号不得落库。
    assert client.get("/api/admin/users", headers=auth_headers).json() == [] or all(
        item["email"] != "operator-tries@example.invalid"
        for item in client.get("/api/admin/users", headers=auth_headers).json()
    )


@pytest.mark.parametrize("method,path", [
    ("GET", "/api/admin/users"),
    ("POST", "/api/admin/users"),
    ("PUT", "/api/admin/users/x/license"),
    ("POST", "/api/admin/users/x/license/revoke"),
    ("POST", "/api/admin/license-tiers/personal_commercial/revoke"),
])
def test_admin_license_routes_reject_anonymous(client, method, path):
    response = client.request(method, path, json={"tier_id": "personal_commercial"})
    assert response.status_code == 401, (method, path, response.text)
    assert response.json()["code"] == "UNAUTHORIZED"


# --- 激活邀请码边界 ----------------------------------------------------------

def test_activate_invite_email_mismatch(client, auth_headers):
    invite = invite_for(client, auth_headers, "bound@example.invalid")
    response = client.post("/api/license/activate", json={"email": "someone-else@example.invalid", "invite_code": invite})
    assert response.status_code == 422, response.text
    assert response.json()["code"] == "INVITE_EMAIL_MISMATCH"


def test_activate_invite_expired(client, auth_headers):
    invite = invite_for(client, auth_headers, "expired@example.invalid")
    with _db(client).transaction() as connection:
        connection.execute("UPDATE invites SET expires_at=? WHERE code=?", ("2000-01-01T00:00:00+08:00", invite))
    response = client.post("/api/license/activate", json={"email": "expired@example.invalid", "invite_code": invite})
    assert response.status_code == 410, response.text
    assert response.json()["code"] == "INVITE_EXPIRED"


def test_activate_invite_revoked(client, auth_headers):
    invite = invite_for(client, auth_headers, "revoked-invite@example.invalid")
    revoked = client.post(f"/api/admin/invites/{invite}/revoke", headers=auth_headers)
    assert revoked.status_code == 200, revoked.text
    response = client.post("/api/license/activate", json={"email": "revoked-invite@example.invalid", "invite_code": invite})
    assert response.status_code == 409, response.text
    assert response.json()["code"] == "INVITE_REVOKED"


@pytest.mark.parametrize("payload", [
    {"email": "both@example.invalid", "invite_code": "x", "password": "y"},  # 两项都给
    {"email": "neither@example.invalid"},                                     # 两项都不给
])
def test_activate_requires_exactly_one_credential(client, payload):
    response = client.post("/api/license/activate", json=payload)
    assert response.status_code == 422, response.text
    assert response.json()["code"] == "VALIDATION_ERROR"


# --- 口令激活分支 ------------------------------------------------------------

def test_activate_password_unknown_account(client):
    response = client.post("/api/license/activate", json={"email": "ghost@example.invalid", "password": PASSWORD})
    assert response.status_code == 401, response.text
    assert response.json()["code"] == "UNAUTHORIZED"


def test_activate_password_disabled_account(client, auth_headers):
    user_id, _ = _create_and_activate(client, auth_headers, email="disabled@example.invalid")
    with _db(client).transaction() as connection:
        connection.execute("UPDATE license_users SET disabled_at=? WHERE id=?", ("2026-11-03T00:00:00+08:00", user_id))
    response = client.post("/api/license/activate", json={"email": "disabled@example.invalid", "password": PASSWORD})
    assert response.status_code == 401, response.text
    assert response.json()["code"] == "UNAUTHORIZED"


def test_activate_password_account_without_license(client):
    with _db(client).transaction() as connection:
        connection.execute(
            "INSERT INTO license_users (id,email,password_hash,created_at) VALUES (?,?,?,?)",
            ("no-license-user", "nolic@example.invalid", hash_password(PASSWORD), "2026-11-03T00:00:00+08:00"),
        )
    response = client.post("/api/license/activate", json={"email": "nolic@example.invalid", "password": PASSWORD})
    assert response.status_code == 404, response.text
    assert response.json()["code"] == "LICENSE_NOT_FOUND"


# --- 改档 / 吊销 / 建号边界 --------------------------------------------------

def test_change_user_tier_unknown_and_revoked(client, auth_headers):
    user_id, _ = _create_and_activate(client, auth_headers, email="tier-change@example.invalid")
    unknown = client.put(f"/api/admin/users/{user_id}/license", headers=auth_headers, json={"tier_id": "no-such-tier"})
    assert unknown.status_code == 404, unknown.text
    assert unknown.json()["code"] == "LICENSE_TIER_NOT_FOUND"

    assert client.post("/api/admin/license-tiers/enterprise/revoke", headers=auth_headers).status_code == 200
    revoked = client.put(f"/api/admin/users/{user_id}/license", headers=auth_headers, json={"tier_id": "enterprise"})
    assert revoked.status_code == 409, revoked.text
    assert revoked.json()["code"] == "LICENSE_TIER_REVOKED"
    # 改档失败后档位保持原值。
    users = client.get("/api/admin/users", headers=auth_headers).json()
    assert next(item for item in users if item["id"] == user_id)["tier_id"] == "personal_commercial"


def test_change_user_tier_unknown_user(client, auth_headers):
    response = client.put("/api/admin/users/ghost-user/license", headers=auth_headers, json={"tier_id": "personal_commercial"})
    assert response.status_code == 404, response.text
    assert response.json()["code"] == "LICENSE_NOT_FOUND"


def test_revoke_user_license_without_active(client, auth_headers):
    user_id, _ = _create_and_activate(client, auth_headers, email="revoke-twice@example.invalid")
    first = client.post(f"/api/admin/users/{user_id}/license/revoke", headers=auth_headers)
    assert first.status_code == 200, first.text
    assert first.json()["license_status"] == "revoked"
    again = client.post(f"/api/admin/users/{user_id}/license/revoke", headers=auth_headers)
    assert again.status_code == 404, again.text
    assert again.json()["code"] == "ACTIVE_LICENSE_NOT_FOUND"
    ghost = client.post("/api/admin/users/ghost-user/license/revoke", headers=auth_headers)
    assert ghost.status_code == 404
    assert ghost.json()["code"] == "ACTIVE_LICENSE_NOT_FOUND"


def test_revoke_unknown_tier(client, auth_headers):
    response = client.post("/api/admin/license-tiers/no-such-tier/revoke", headers=auth_headers)
    assert response.status_code == 404, response.text
    assert response.json()["code"] == "LICENSE_TIER_NOT_FOUND"


def test_create_user_duplicate_and_validation(client, auth_headers):
    payload = {"email": "dup@example.invalid", "password": PASSWORD, "tier_id": "personal_commercial"}
    assert client.post("/api/admin/users", headers=auth_headers, json=payload).status_code == 201
    duplicate = client.post("/api/admin/users", headers=auth_headers, json=payload)
    assert duplicate.status_code == 409, duplicate.text
    assert duplicate.json()["code"] == "LICENSE_USER_EXISTS"

    bad_email = client.post("/api/admin/users", headers=auth_headers, json=dict(payload, email="not-an-email"))
    assert bad_email.status_code == 422
    assert bad_email.json()["code"] == "VALIDATION_ERROR"
    short_pw = client.post("/api/admin/users", headers=auth_headers, json=dict(payload, email="short@example.invalid", password="short"))
    assert short_pw.status_code == 422
    assert short_pw.json()["code"] == "VALIDATION_ERROR"