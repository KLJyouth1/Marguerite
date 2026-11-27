"""桌面设备授权路由的越权 / 跨租户 / 限流边界补测（任务#13）。

test_device_flow / test_device_limit 覆盖了 happy path、重放与设备上限，
但以下高危分支此前无测试：
* /api/v1/desktop/approve 的非法 action（422）、member 越权（403 ORG_ADMIN_REQUIRED）、
  跨组织（403 ORG_MEMBERSHIP_REQUIRED）、过期设备码（410）；
* /api/license/device/poll 被拒绝（403 ACCESS_DENIED）、批准后过期（410）；
* /api/license/device/start 同 IP 第 11 次限流（429 DEVICE_CODE_RATE_LIMITED）；
* 用户吊销设备按 user 隔离（跨用户 404）、写操作缺 CSRF（403）；
* 后台吊销设备按 org 隔离（跨组织 404）、缺管理员凭证（401）。

只读生产代码；断言含状态码 + 响应体 code + 设备/设备码的数据库副作用。
"""
from __future__ import annotations

import sqlite3

from .conftest import PASSWORD


def _raw(client):
    path = client.app.state.settings.database_url.removeprefix("sqlite:///")
    connection = sqlite3.connect(path)
    connection.row_factory = sqlite3.Row
    return connection


def _register(client, email: str, org_name: str):
    response = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": org_name, "device_name": "pytest",
        "agreements": [
            {"code": item["code"], "version": item["version"]}
            for item in client.get("/api/eco/agreements?context=register").json()["items"]
        ],
    })
    assert response.status_code == 201, response.text
    identity = response.json()
    return identity, identity["memberships"][0]["org_id"], {"X-CSRF-Token": identity["csrf_token"]}


def _start(client, name: str = "desktop"):
    response = client.post("/api/license/device/start", json={"client_name": name})
    assert response.status_code == 200, response.text
    return response.json()


def _approve(client, csrf, org_id: str, user_code: str, action: str = "approve"):
    return client.post("/api/v1/desktop/approve", headers=csrf, json={
        "user_code": user_code, "org_id": org_id, "action": action,
    })


def _bind(client, csrf, org_id: str, name: str = "desktop"):
    challenge = _start(client, name)
    approved = _approve(client, csrf, org_id, challenge["user_code"])
    assert approved.status_code == 200, approved.text
    poll = client.post("/api/license/device/poll", json={"device_code": challenge["device_code"]})
    assert poll.status_code == 200, poll.text
    return challenge, poll.json()


def _add_member(client, org_id: str, user_id: str, role: str = "member"):
    from app.multitenant.util import now_ms

    connection = _raw(client)
    try:
        connection.execute(
            "INSERT INTO mt_memberships (org_id,user_id,role,created_at_ms) VALUES (?,?,?,?)",
            (org_id, user_id, role, now_ms()),
        )
        connection.commit()
    finally:
        connection.close()


def _grant_status(client, user_code: str) -> str:
    connection = _raw(client)
    try:
        row = connection.execute("SELECT status FROM desktop_device_grants WHERE user_code=?", (user_code,)).fetchone()
        return row["status"] if row is not None else ""
    finally:
        connection.close()


def _device_revoked(client, device_id: str):
    connection = _raw(client)
    try:
        row = connection.execute("SELECT revoked_at_ms FROM desktop_devices WHERE id=?", (device_id,)).fetchone()
        return None if row is None else row["revoked_at_ms"]
    finally:
        connection.close()


def _expire_grant(client, user_code: str):
    connection = _raw(client)
    try:
        connection.execute("UPDATE desktop_device_grants SET expires_at_ms=1 WHERE user_code=?", (user_code,))
        connection.commit()
    finally:
        connection.close()


# --- approve 鉴权 / 边界 -----------------------------------------------------

def test_desktop_approve_invalid_action_is_422(mt_client):
    _, org, csrf = _register(mt_client, "dev-action@example.invalid", "Dev Action")
    challenge = _start(mt_client)
    response = _approve(mt_client, csrf, org, challenge["user_code"], action="maybe")
    assert response.status_code == 422, response.text
    assert response.json()["code"] == "VALIDATION_ERROR"
    assert _grant_status(mt_client, challenge["user_code"]) == "pending"  # 非法动作未改写设备码


def test_desktop_approve_by_member_is_403_admin_required(mt_client):
    _, org_a, _ = _register(mt_client, "dev-owner@example.invalid", "Dev Owner")
    identity_b, _, csrf_b = _register(mt_client, "dev-member@example.invalid", "Dev Member")
    _add_member(mt_client, org_a, identity_b["user"]["id"], "member")
    challenge = _start(mt_client)
    response = _approve(mt_client, csrf_b, org_a, challenge["user_code"])
    assert response.status_code == 403, response.text
    assert response.json()["code"] == "ORG_ADMIN_REQUIRED"
    assert _grant_status(mt_client, challenge["user_code"]) == "pending"


def test_desktop_approve_cross_org_is_403_membership_required(mt_client):
    _, org_a, _ = _register(mt_client, "dev-a@example.invalid", "Dev A")
    _, _, csrf_b = _register(mt_client, "dev-b@example.invalid", "Dev B")
    challenge = _start(mt_client)
    response = _approve(mt_client, csrf_b, org_a, challenge["user_code"])
    assert response.status_code == 403, response.text
    assert response.json()["code"] == "ORG_MEMBERSHIP_REQUIRED"
    assert _grant_status(mt_client, challenge["user_code"]) == "pending"


def test_desktop_approve_expired_code_is_410(mt_client):
    _, org, csrf = _register(mt_client, "dev-exp@example.invalid", "Dev Exp")
    challenge = _start(mt_client)
    _expire_grant(mt_client, challenge["user_code"])
    response = _approve(mt_client, csrf, org, challenge["user_code"])
    assert response.status_code == 410, response.text
    assert response.json()["code"] == "DEVICE_CODE_EXPIRED"


# --- poll 边界 ---------------------------------------------------------------

def test_desktop_poll_denied_is_403(mt_client):
    _, org, csrf = _register(mt_client, "dev-deny@example.invalid", "Dev Deny")
    challenge = _start(mt_client)
    denied = _approve(mt_client, csrf, org, challenge["user_code"], action="deny")
    assert denied.status_code == 200, denied.text
    assert denied.json()["status"] == "denied"
    poll = mt_client.post("/api/license/device/poll", json={"device_code": challenge["device_code"]})
    assert poll.status_code == 403, poll.text
    assert poll.json()["code"] == "ACCESS_DENIED"


def test_desktop_poll_expired_after_approve_is_410(mt_client):
    _, org, csrf = _register(mt_client, "dev-poll-exp@example.invalid", "Dev Poll Exp")
    challenge = _start(mt_client)
    assert _approve(mt_client, csrf, org, challenge["user_code"]).status_code == 200
    _expire_grant(mt_client, challenge["user_code"])
    poll = mt_client.post("/api/license/device/poll", json={"device_code": challenge["device_code"]})
    assert poll.status_code == 410, poll.text
    assert poll.json()["code"] == "DEVICE_CODE_EXPIRED"


# --- start 限流 --------------------------------------------------------------

def test_desktop_start_rate_limited_per_ip(mt_client):
    for index in range(10):
        _start(mt_client, f"d{index}")
    blocked = mt_client.post("/api/license/device/start", json={"client_name": "d10"})
    assert blocked.status_code == 429, blocked.text
    assert blocked.json()["code"] == "DEVICE_CODE_RATE_LIMITED"


# --- 设备吊销隔离 ------------------------------------------------------------

def test_desktop_device_revoke_is_user_scoped(mt_client):
    _, org_a, csrf_a = _register(mt_client, "dev-rev-a@example.invalid", "Dev Rev A")
    _, tokens = _bind(mt_client, csrf_a, org_a, "a-desktop")
    device_id = tokens["device"]["id"]
    _, _, csrf_b = _register(mt_client, "dev-rev-b@example.invalid", "Dev Rev B")

    cross = mt_client.delete(f"/api/v1/desktop/devices/{device_id}", headers=csrf_b)
    assert cross.status_code == 404, cross.text
    assert cross.json()["code"] == "DESKTOP_DEVICE_NOT_FOUND"
    assert _device_revoked(mt_client, device_id) is None  # A 的设备未被 B 吊销


def test_desktop_device_revoke_requires_csrf(mt_client):
    _, org, csrf = _register(mt_client, "dev-csrf@example.invalid", "Dev CSRF")
    _, tokens = _bind(mt_client, csrf, org, "csrf-desktop")
    device_id = tokens["device"]["id"]
    response = mt_client.delete(f"/api/v1/desktop/devices/{device_id}")  # 会话 cookie，缺 X-CSRF-Token
    assert response.status_code == 403, response.text
    assert response.json()["code"] == "CSRF_REQUIRED"
    assert _device_revoked(mt_client, device_id) is None


def test_admin_device_revoke_is_org_scoped(mt_client, auth_headers):
    _, org_a, csrf_a = _register(mt_client, "dev-adm-a@example.invalid", "Dev Adm A")
    _, tokens = _bind(mt_client, csrf_a, org_a, "adm-desktop")
    device_id = tokens["device"]["id"]
    _, org_b, _ = _register(mt_client, "dev-adm-b@example.invalid", "Dev Adm B")

    cross = mt_client.post(f"/api/admin/billing/orgs/{org_b}/devices/{device_id}/revoke", headers=auth_headers)
    assert cross.status_code == 404, cross.text
    assert cross.json()["code"] == "DESKTOP_DEVICE_NOT_FOUND"
    assert _device_revoked(mt_client, device_id) is None

    ok = mt_client.post(f"/api/admin/billing/orgs/{org_a}/devices/{device_id}/revoke", headers=auth_headers)
    assert ok.status_code == 200, ok.text
    assert ok.json()["revoked"] is True
    assert _device_revoked(mt_client, device_id) is not None


def test_admin_device_revoke_requires_admin(mt_client):
    _, org, csrf = _register(mt_client, "dev-adm-noauth@example.invalid", "Dev Adm NoAuth")
    _, tokens = _bind(mt_client, csrf, org, "noauth-desktop")
    device_id = tokens["device"]["id"]
    response = mt_client.post(f"/api/admin/billing/orgs/{org}/devices/{device_id}/revoke")  # 无管理员凭证
    assert response.status_code == 401, response.text
    assert response.json()["code"] == "UNAUTHORIZED"
    assert _device_revoked(mt_client, device_id) is None