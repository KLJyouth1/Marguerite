from __future__ import annotations

from app.multitenant.payments import SandboxProvider


def admin_headers(client):
    login = client.post("/api/admin/login", json={"username": "owner", "password": "test-password"})
    assert login.status_code == 200, login.text
    pending = login.json()
    verified = client.post(
        "/api/admin/login/key", json={"key": client.app.state.test_admin_key},
        headers={"X-Admin-CSRF": pending["csrf_token"]},
    )
    assert verified.status_code == 200, verified.text
    return {"X-Admin-CSRF": verified.json()["csrf_token"]}


def register_user(client, email="audit-owner@example.invalid"):
    response = client.post("/api/v1/auth/register", json={
        "email": email, "password": "correct horse battery", "org_name": "Audit Org", "device_name": "pytest",
        "agreements": [
            {"code": item["code"], "version": item["version"]}
            for item in client.get("/api/eco/agreements?context=register").json()["items"]
        ],
    })
    assert response.status_code == 201, response.text
    return response.json()


def test_price_campaign_and_manual_quota_changes_are_audited(mt_client):
    identity = register_user(mt_client)
    org_id = identity["memberships"][0]["org_id"]
    headers = admin_headers(mt_client)

    price = mt_client.put("/api/v1/admin/plans/cloud_starter", json={"price_minor": 2000, "active": True}, headers=headers)
    assert price.status_code == 200, price.text
    campaign = mt_client.put("/api/v1/admin/campaigns/audit-sale", json={
        "starts_at_ms": 0, "ends_at_ms": 4_000_000_000_000, "percent_off": 50, "priority": 10, "active": True,
    }, headers=headers)
    assert campaign.status_code == 200, campaign.text

    order = mt_client.post(
        f"/api/v1/orgs/{org_id}/orders", json={"plan_code": "cloud_starter", "provider": "sandbox"},
        headers={"Idempotency-Key": "audit-order", "X-CSRF-Token": identity["csrf_token"]},
    )
    assert order.status_code == 201, order.text
    assert order.json()["amount_minor"] == 1000
    callback_headers, body = SandboxProvider("test-sandbox-secret").callback(order.json(), "audit-paid", "paid")
    paid = mt_client.post("/api/v1/payments/sandbox/callback", content=body, headers=callback_headers)
    assert paid.status_code == 200, paid.text

    # 当期 granted = 注册试用 300_000 + cloud_starter 3_000_000（bec1cb7f）；
    # 人工补偿 +5 后为 3_300_005，hard_limit 同步抬到同值。
    adjusted = mt_client.post(f"/api/v1/admin/orgs/{org_id}/quota/adjust", json={
        "unit": "token", "delta": 5, "hard_limit": 3_300_005, "reason": "人工补偿",
    }, headers=headers)
    assert adjusted.status_code == 200, adjusted.text
    assert adjusted.json()["granted"] == 3_300_005
    assert adjusted.json()["hard_limit"] == 3_300_005

    # mt_audit_log 的后台查询面是 /api/admin/billing/audit（billing/admin_api.py）。
    # /api/v1/admin/audit 已由管控闭环治理引擎接管（governance/router.py，先挂载，
    # 返回 {"entries": [...]} 治理审计；website/admin/audit.html 是其产品消费方），
    # 不再回 mt_audit_log——本用例断言的是计费/价格/配额操作留痕，走 billing 面。
    audit = mt_client.get("/api/admin/billing/audit", headers=headers)
    assert audit.status_code == 200, audit.text
    rows = audit.json()
    actions = {row["action"] for row in rows}
    assert {"price.update", "campaign.upsert", "quota.adjust"} <= actions
    assert all(row["actor_id"] for row in rows if row["action"] in actions)
