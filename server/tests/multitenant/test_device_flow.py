from __future__ import annotations

PASSWORD = "correct horse battery"


def _register(mt_client, email: str, org_name: str) -> dict:
    registered = mt_client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD,
        "org_name": org_name, "device_name": "browser",
        "agreements": [
            {"code": item["code"], "version": item["version"]}
            for item in mt_client.get("/api/eco/agreements?context=register").json()["items"]
        ],
    })
    assert registered.status_code == 201, registered.text
    return registered.json()


def test_device_code_full_http_flow_and_replay(mt_client):
    started = mt_client.post("/api/v1/auth/device/code", json={})
    assert started.status_code == 200, started.text
    challenge = started.json()
    # verification_uri 必须是可交互页面而不是 POST 接口（#9）：旧值指向
    # /api/v1/auth/device/verify，浏览器点开只会 405。
    assert challenge["verification_uri"] == "http://127.0.0.1/device.html"
    assert challenge["verification_uri_complete"] == (
        f"http://127.0.0.1/device.html?user_code={challenge['user_code']}"
    )
    assert challenge["verification_uri_complete"].startswith("http://127.0.0.1/")

    pending = mt_client.post("/api/v1/auth/device/token", json={"device_code": challenge["device_code"]})
    assert pending.status_code == 400
    assert pending.json()["code"] == "AUTHORIZATION_PENDING"

    identity = _register(mt_client, "device@example.invalid", "Device Org")
    org_id = identity["memberships"][0]["org_id"]
    approved = mt_client.post("/api/v1/auth/device/verify", json={
        "user_code": challenge["user_code"], "org_id": org_id, "action": "approve",
    }, headers={"X-CSRF-Token": identity["csrf_token"]})
    assert approved.status_code == 200, approved.text
    assert approved.json()["status"] == "approved"

    token = mt_client.post("/api/v1/auth/device/token", json={"device_code": challenge["device_code"]})
    assert token.status_code == 200, token.text
    tokens = token.json()
    assert tokens["access_token"]
    assert tokens["refresh_token"]
    assert tokens["memberships"][0]["org_id"] == org_id

    me = mt_client.get("/api/v1/auth/me", headers={"Authorization": f"Bearer {tokens['access_token']}"})
    assert me.status_code == 200, me.text
    assert me.json()["user"]["id"] == identity["user"]["id"]

    replay = mt_client.post("/api/v1/auth/device/token", json={"device_code": challenge["device_code"]})
    assert replay.status_code == 409
    assert replay.json()["code"] == "DEVICE_CODE_CONSUMED"


def test_device_grant_list_and_revoke_revokes_exchanged_session(mt_client):
    identity = _register(mt_client, "revoke@example.invalid", "Revoke Org")
    org_id = identity["memberships"][0]["org_id"]
    challenge = mt_client.post("/api/v1/auth/device/code", json={"client_name": "Marguerite Desktop"}).json()
    approved = mt_client.post("/api/v1/auth/device/verify", json={
        "user_code": challenge["user_code"], "org_id": org_id, "action": "approve",
    }, headers={"X-CSRF-Token": identity["csrf_token"]})
    assert approved.status_code == 200, approved.text
    exchanged = mt_client.post("/api/v1/auth/device/token", json={"device_code": challenge["device_code"]})
    assert exchanged.status_code == 200, exchanged.text
    access_token = exchanged.json()["access_token"]

    listed = mt_client.get("/api/v1/auth/device/grants")
    assert listed.status_code == 200, listed.text
    items = listed.json()["items"]
    assert len(items) == 1
    grant = items[0]
    assert grant["user_code"] == challenge["user_code"]
    assert grant["client_name"] == "Marguerite Desktop"
    assert grant["status"] == "consumed"
    assert grant["session_id"]
    assert "device_code_hash" not in grant
    session_id = grant["session_id"]

    revoked = mt_client.request("DELETE", f"/api/v1/auth/device/grants/{challenge['user_code']}",
                                headers={"X-CSRF-Token": identity["csrf_token"]})
    assert revoked.status_code == 200, revoked.text
    body = revoked.json()
    assert body["revoked"] is True
    assert body["status"] == "consumed"
    assert body["revoked_at_ms"]
    assert body["session_id"] == session_id
    assert body["session_revoked"] is True

    # 撤销后设备码换出的 Bearer 会话立即失效（/auth/me 401），且会话列表里标为已撤销。
    after = mt_client.get("/api/v1/auth/me", headers={"Authorization": f"Bearer {access_token}"})
    assert after.status_code == 401, after.text
    sessions = mt_client.get("/api/v1/auth/sessions").json()
    target = next(item for item in sessions if item["id"] == session_id)
    assert target["revoked_at_ms"] is not None

    # 幂等：再次撤销不重复吊销，也不报错。
    again = mt_client.request("DELETE", f"/api/v1/auth/device/grants/{challenge['user_code']}",
                              headers={"X-CSRF-Token": identity["csrf_token"]})
    assert again.status_code == 200, again.text
    assert again.json()["revoked"] is True
    assert again.json()["session_revoked"] is False


def test_revoking_approved_grant_before_exchange_denies_polling_client(mt_client):
    identity = _register(mt_client, "approved-revoke@example.invalid", "Approved Org")
    org_id = identity["memberships"][0]["org_id"]
    challenge = mt_client.post("/api/v1/auth/device/code", json={}).json()

    # 未批准的设备码还没有归属用户（user_id 为空），任何账户都列不到、也撤不了。
    early = mt_client.request("DELETE", f"/api/v1/auth/device/grants/{challenge['user_code']}",
                              headers={"X-CSRF-Token": identity["csrf_token"]})
    assert early.status_code == 404
    assert early.json()["code"] == "DEVICE_GRANT_NOT_FOUND"

    approved = mt_client.post("/api/v1/auth/device/verify", json={
        "user_code": challenge["user_code"], "org_id": org_id, "action": "approve",
    }, headers={"X-CSRF-Token": identity["csrf_token"]})
    assert approved.status_code == 200, approved.text

    revoked = mt_client.request("DELETE", f"/api/v1/auth/device/grants/{challenge['user_code']}",
                                headers={"X-CSRF-Token": identity["csrf_token"]})
    assert revoked.status_code == 200, revoked.text
    assert revoked.json()["status"] == "denied"
    assert revoked.json()["session_revoked"] is False

    polled = mt_client.post("/api/v1/auth/device/token", json={"device_code": challenge["device_code"]})
    assert polled.status_code == 403
    assert polled.json()["code"] == "ACCESS_DENIED"

    listed = mt_client.get("/api/v1/auth/device/grants").json()["items"]
    assert len(listed) == 1
    assert listed[0]["status"] == "denied"
    assert listed[0]["revoked_at_ms"] is not None


def test_device_grant_revoke_is_scoped_to_owner(mt_client):
    owner = _register(mt_client, "owner-grant@example.invalid", "Owner Org")
    challenge = mt_client.post("/api/v1/auth/device/code", json={}).json()
    mt_client.post("/api/v1/auth/device/verify", json={
        "user_code": challenge["user_code"], "org_id": owner["memberships"][0]["org_id"],
        "action": "approve",
    }, headers={"X-CSRF-Token": owner["csrf_token"]})
    mt_client.post("/api/v1/auth/device/token", json={"device_code": challenge["device_code"]})

    # 注册第二个用户会覆盖客户端的会话 cookie：用它的会话验证越权边界。
    other = _register(mt_client, "other-grant@example.invalid", "Other Org")
    assert mt_client.get("/api/v1/auth/device/grants").json()["items"] == []
    denied = mt_client.request("DELETE", f"/api/v1/auth/device/grants/{challenge['user_code']}",
                               headers={"X-CSRF-Token": other["csrf_token"]})
    assert denied.status_code == 404
    assert denied.json()["code"] == "DEVICE_GRANT_NOT_FOUND"

    # 所有者本人仍能看到并保留这条记录（未被他人撤销）：重新登录换回所有者会话。
    relogin = mt_client.post("/api/v1/auth/login", json={
        "email": "owner-grant@example.invalid", "password": PASSWORD, "device_name": "browser",
    })
    assert relogin.status_code == 200, relogin.text
    assert len(mt_client.get("/api/v1/auth/device/grants").json()["items"]) == 1
