from __future__ import annotations


def test_admin_can_adjust_quota_and_rpm_with_readback(client, auth_headers, gateway_seed,
                                                       gateway_key):
    org_id = gateway_seed["org_id"]
    key_id = gateway_key["info"]["id"]

    detail = client.get(f"/api/admin/billing/orgs/{org_id}", headers=auth_headers)
    assert detail.status_code == 200, detail.text
    body = detail.json()
    quota = {row["unit"]: row for row in body["quota"]}
    assert quota["token"]["granted"] == 1_000_000
    assert body["gateway_ready"] is True
    assert any(key["id"] == key_id for key in body["keys"])

    payload = {"unit": "token", "delta": 5000, "reason": "B3 测试加额度",
               "idempotency_key": "b3-quota-adjust-1"}
    adjusted = client.post(
        f"/api/admin/billing/orgs/{org_id}/quota/adjust", json=payload, headers=auth_headers,
    )
    assert adjusted.status_code == 200, adjusted.text
    result = adjusted.json()
    assert result["duplicate"] is False
    assert result["quota"]["granted"] == 1_005_000
    assert result["quota"]["hard_limit"] >= 1_005_000

    # 同一幂等键重复提交：不得再加一次额度。
    replay = client.post(
        f"/api/admin/billing/orgs/{org_id}/quota/adjust", json=payload, headers=auth_headers,
    )
    assert replay.status_code == 200, replay.text
    assert replay.json()["duplicate"] is True
    assert replay.json()["quota"]["granted"] == 1_005_000

    # 回读：再次请求组织详情，必须看到落库后的值。
    reread = client.get(f"/api/admin/billing/orgs/{org_id}", headers=auth_headers).json()
    assert {row["unit"]: row for row in reread["quota"]}["token"]["granted"] == 1_005_000

    rpm = client.post(
        f"/api/admin/billing/orgs/{org_id}/rpm",
        json={"key_id": key_id, "rpm": 45},
        headers=auth_headers,
    )
    assert rpm.status_code == 200, rpm.text
    assert rpm.json()["updated"] == 1
    assert rpm.json()["keys"][0]["rpm"] == 45
    reread_key = client.get(f"/api/admin/billing/orgs/{org_id}", headers=auth_headers).json()
    assert {key["id"]: key for key in reread_key["keys"]}[key_id]["rpm"] == 45

    # 不能把授予额度调到低于已消耗。
    too_low = client.post(
        f"/api/admin/billing/orgs/{org_id}/quota/adjust",
        json={"unit": "token", "delta": -1_005_001, "reason": "越界测试"},
        headers=auth_headers,
    )
    assert too_low.status_code == 409
    assert too_low.json()["code"] == "QUOTA_BELOW_CONSUMED"

    audit = client.get("/api/admin/billing/audit?limit=50", headers=auth_headers).json()
    actions = {row["action"] for row in audit}
    assert "quota.admin_adjust" in actions
    assert "key.rpm_update" in actions
