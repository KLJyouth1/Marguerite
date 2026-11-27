from __future__ import annotations

from app.multitenant.payments import SandboxProvider


def admin_site(client, value: str):
    login = client.post("/api/admin/login", json={"username": "owner", "password": "test-password"})
    assert login.status_code == 200, login.text
    pending = login.json()
    verified = client.post(
        "/api/admin/login/key", json={"key": client.app.state.test_admin_key},
        headers={"X-Admin-CSRF": pending["csrf_token"]},
    )
    assert verified.status_code == 200, verified.text
    response = client.put(
        "/api/admin/site", json={"site_base_url": value},
        headers={"X-Admin-CSRF": verified.json()["csrf_token"]},
    )
    assert response.status_code == 200, response.text
    return response.json()


def register_and_login(client):
    registered = client.post("/api/v1/auth/register", json={
        "email": "local@example.invalid", "password": "correct horse battery",
        "org_name": "Local", "device_name": "local-test",
        "agreements": [
            {"code": item["code"], "version": item["version"]}
            for item in client.get("/api/eco/agreements?context=register").json()["items"]
        ],
    })
    assert registered.status_code == 201, registered.text
    body = registered.json()
    cookie = registered.headers["set-cookie"].lower()
    assert "httponly" in cookie
    assert "domain=" not in cookie
    assert "secure" not in cookie
    logout = client.post("/api/v1/auth/logout", headers={"X-CSRF-Token": body["csrf_token"]})
    assert logout.status_code == 200, logout.text
    login = client.post("/api/v1/auth/login", json={
        "email": "local@example.invalid", "password": "correct horse battery", "device_name": "local-test",
    })
    assert login.status_code == 200, login.text
    return body, login.json()


def create_order(client, org_id: str, csrf: str, key: str, host: str | None = None):
    headers = {"Idempotency-Key": key, "X-CSRF-Token": csrf}
    if host:
        headers["Host"] = host
    response = client.post(
        f"/api/v1/orgs/{org_id}/orders", json={"plan_code": "cloud_starter", "provider": "sandbox"},
        headers=headers,
    )
    assert response.status_code == 201, response.text
    return response.json()


def test_empty_base_url_full_flow_and_old_order_snapshot_survives_change(mt_client):
    original, login = register_and_login(mt_client)
    org_id = login["memberships"][0]["org_id"]
    csrf = login["csrf_token"]
    assert original["delivery"]["mode"] == "sandbox"
    assert original["delivery"]["debug_url"].startswith("http://127.0.0.1/")

    old_order = create_order(mt_client, org_id, csrf, "old-order")
    assert old_order["notify_url"] == "http://127.0.0.1/api/v1/payments/sandbox/callback"

    changed = admin_site(mt_client, "https://configured.invalid:8443/prefix/")
    assert changed["site_base_url"] == "https://configured.invalid:8443/prefix"
    # 配置的站点基址只对非回环请求生效；回环请求保持自包含，避免本地测试/开发
    # 把回调写成未来正式域名。用 Host 模拟外部访问来验证配置快照。
    new_order = create_order(mt_client, org_id, csrf, "new-order", host="configured.invalid")
    assert new_order["notify_url"] == "https://configured.invalid:8443/prefix/api/v1/payments/sandbox/callback"

    recovery = mt_client.post(
        "/api/v1/auth/password/forgot", json={"email": "local@example.invalid"},
        headers={"Host": "configured.invalid"},
    )
    assert recovery.status_code == 200, recovery.text
    assert recovery.json()["delivery"]["debug_url"].startswith("https://configured.invalid:8443/prefix/")

    headers, body = SandboxProvider("test-sandbox-secret").callback(old_order, "old-paid", "paid")
    callback = mt_client.post("/api/v1/payments/sandbox/callback", content=body, headers=headers)
    assert callback.status_code == 200, callback.text
    assert callback.json()["order"]["status"] == "paid"
    assert callback.json()["mode"] == "sandbox"

    reread = mt_client.get(f"/api/v1/orgs/{org_id}/orders/{old_order['id']}")
    assert reread.status_code == 200, reread.text
    assert reread.json()["notify_url"] == "http://127.0.0.1/api/v1/payments/sandbox/callback"
    assert mt_client.app.state.settings.site_base_url == "https://configured.invalid:8443/prefix"


def test_invalid_or_empty_base_url_does_not_prevent_startup(mt_client):
    assert admin_site(mt_client, "")["site_base_url"] == ""
    assert admin_site(mt_client, "not a valid url but still allowed")["warning"] is not None
    health = mt_client.get("/api/health")
    assert health.status_code == 200, health.text
