from __future__ import annotations


def test_legacy_gateway_console_redirects_to_unified_admin(client):
    login = client.post("/api/admin/login", json={"password": "test-password"})
    assert login.status_code == 200, login.text
    pending = login.json()
    verified = client.post(
        "/api/admin/login/key", json={"key": client.app.state.test_admin_key},
        headers={"X-Admin-CSRF": pending["csrf_token"]},
    )
    assert verified.status_code == 200, verified.text
    response = client.get("/gateway/", follow_redirects=False)
    assert response.status_code == 303
    assert response.headers["location"] == "/admin/?view=models"
    page = client.get("/admin/?view=models")
    assert page.status_code == 200
    assert "运营总控台" in page.text


def test_gateway_api_is_not_publicly_writable(client):
    # 控制面写操作必须有管理员令牌；数据面密钥不能用于控制面
    response = client.post("/api/gateway/admin/channels", json={})
    assert response.status_code == 401
    response = client.get("/api/gateway/admin/channels")
    assert response.status_code == 401
