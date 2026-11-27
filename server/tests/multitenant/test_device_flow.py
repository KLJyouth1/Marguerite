from __future__ import annotations


def test_device_code_full_http_flow_and_replay(mt_client):
    started = mt_client.post("/api/v1/auth/device/code", json={})
    assert started.status_code == 200, started.text
    challenge = started.json()
    assert challenge["verification_uri_complete"].startswith("http://127.0.0.1/")

    pending = mt_client.post("/api/v1/auth/device/token", json={"device_code": challenge["device_code"]})
    assert pending.status_code == 400
    assert pending.json()["code"] == "AUTHORIZATION_PENDING"

    registered = mt_client.post("/api/v1/auth/register", json={
        "email": "device@example.invalid", "password": "correct horse battery",
        "org_name": "Device Org", "device_name": "browser",
        "agreements": [
            {"code": item["code"], "version": item["version"]}
            for item in mt_client.get("/api/eco/agreements?context=register").json()["items"]
        ],
    })
    assert registered.status_code == 201, registered.text
    identity = registered.json()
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
