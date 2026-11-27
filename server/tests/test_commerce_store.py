from __future__ import annotations

import json
import os
from contextlib import closing

from app.db import connect
from app.multitenant.util import now_ms


def _admin(auth_headers):
    return auth_headers


def test_public_catalog_is_brand_only(client):
    response = client.get("/api/store/catalog")
    assert response.status_code == 200
    data = response.json()
    assert data["source"] == "live"
    assert len(data["plans"]) == 5
    assert len(data["packs"]) == 5
    # 公开目录只发布真实已接入的模型；预留条目留在后台 draft，不能凑数。
    assert [item["id"] for item in data["models"]] == ["marguerite-m-lite"]
    # 旧 sf_rights 的 21 条键已退出公开响应，只能通过 feature_catalog 提供名称与分类。
    assert "rights" not in data
    catalog = {item["key"]: item for item in data["feature_catalog"]}
    assert len(catalog) >= 10
    assert catalog["workbench.chat"]["name"] == "工作台对话"
    assert catalog["workbench.chat"]["category"] == "workbench"
    # 每个计划返回的权益键都必须能在 feature_catalog 里查到名称，前端不再显示原始键名。
    for plan in data["plans"]:
        assert plan["features_source"] == "license_tiers.feature_keys_json"
        assert set(plan["features"]) <= set(catalog), plan["plan_code"]
        assert plan["features"] == plan["rights"]
    # 旧键的归宿落库：21 条，只有 governance.org 有明确映射。
    legacy = {item["legacy_key"]: item for item in data["legacy_rights_map"]}
    assert len(legacy) == 21
    assert legacy["governance.org"]["replacement_key"] == "organization.workspace"
    assert legacy["governance.org"]["status"] == "mapped"
    assert all(
        item["status"] == "retired" for key, item in legacy.items() if key != "governance.org"
    )
    blob = json.dumps(data, ensure_ascii=False).lower()
    for leaked in ("upstream", "provider", "source_type", "byok", "licensed"):
        assert leaked not in blob, f"对外目录泄露了 {leaked}"
    model = data["models"][0]
    assert model["owned_by"] == "marguerite"
    assert model["version"]
    assert model["pricing"]["input_micros_per_mtok"] >= 0


def test_admin_rights_dictionary_is_feature_catalog(client, auth_headers):
    """后台的权益字典也只能是 mt_feature_catalog，不能再回到底座旧表。"""
    response = client.get("/api/commerce/admin/rights", headers=auth_headers)
    assert response.status_code == 200, response.text
    body = response.json()
    assert body["source"] == "license_tiers.feature_keys_json"
    keys = {item["key"] for item in body["data"]}
    assert "workbench.chat" in keys
    assert "workbench.file_intel" not in keys
    plans = client.get("/api/commerce/admin/plans", headers=auth_headers).json()
    assert "rights" not in plans
    assert {item["key"] for item in plans["feature_catalog"]} == keys


def test_tier_ladder_is_monotone_in_public_catalog(client):
    """升档不能掉能力：高一档必须是低一档的超集，否则官网矩阵会自相矛盾。"""
    plans = sorted(client.get("/api/store/catalog").json()["plans"], key=lambda item: item["sort_order"])
    assert [item["plan_code"] for item in plans] == [
        "cloud_free", "cloud_starter", "cloud_pro", "cloud_team", "cloud_enterprise",
    ]
    previous: set[str] = set()
    for plan in plans:
        allowed = set(plan["features"])
        denied = set(plan["denied_features"])
        assert not (allowed & denied), f"{plan['plan_code']} 既允许又拒绝：{allowed & denied}"
        assert previous <= allowed, f"{plan['plan_code']} 缺少低档权益：{previous - allowed}"
        previous = allowed
    # 个人档显式「不含」组织工作区，而不是靠数组里没有来暗示漏填。
    individual = {item["plan_code"]: set(item["denied_features"]) for item in plans}
    for code in ("cloud_free", "cloud_starter", "cloud_pro"):
        assert "organization.workspace" in individual[code]
    assert "organization.workspace" not in individual["cloud_team"]


def test_support_commercial_flag_comes_from_catalog(client):
    """「未启用」的唯一判据是 feature_catalog.always_disabled，不是前端硬编码。"""
    data = client.get("/api/store/catalog").json()
    by_key = {item["key"]: item for item in data["feature_catalog"]}
    assert by_key["support.commercial"]["always_disabled"] is True
    assert by_key["support.commercial"]["default_enabled"] is False
    # default_enabled 不能当判据：这些键默认关，但计划确实发放。
    for key in ("workbench.tools.shell", "market.private.read", "organization.workspace"):
        assert by_key[key]["default_enabled"] is False
        assert by_key[key]["always_disabled"] is False


def test_admin_surface_requires_token(client):
    assert client.get("/api/commerce/admin/models").status_code == 401
    assert client.get("/api/commerce/admin/overview").status_code == 401
    assert client.post("/api/commerce/admin/models", json={"id": "x"}).status_code == 401


def test_model_identity_lifecycle(client, auth_headers):
    payload = {
        "id": "marguerite-test-x",
        "display_name": "Marguerite Test X",
        "family": "T",
        "version": "2027.01",
        "release_stage": "preview",
        "context_window": 65536,
        "max_output": 8192,
        "capabilities": ["stream", "tools"],
        "summary": "测试模型",
        "highlights": ["身份注入"],
        "pricing": {"input_micros_per_mtok": 1_000_000, "output_micros_per_mtok": 4_000_000},
        "status": "draft",
    }
    created = client.post("/api/commerce/admin/models", json=payload, headers=auth_headers)
    assert created.status_code == 201, created.text
    assert created.json()["version"] == "2027.01"

    updated = client.put(
        "/api/commerce/admin/models/marguerite-test-x",
        json={"version": "2027.02", "status": "published"},
        headers=auth_headers,
    )
    assert updated.status_code == 200
    assert updated.json()["version"] == "2027.02"

    catalog = client.get("/api/store/catalog").json()
    card = next(item for item in catalog["models"] if item["id"] == "marguerite-test-x")
    assert card["version"] == "2027.02"
    assert card["pricing"]["output_micros_per_mtok"] == 4_000_000

    alias = client.post(
        "/api/commerce/admin/models/marguerite-test-x/aliases",
        json={"alias": "gpt-legacy-mini", "note": "旧客户端兼容"},
        headers=auth_headers,
    )
    assert alias.status_code == 201

    from app.commerce import store as commerce_store

    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        resolved, hit = commerce_store.resolve_alias(connection, "gpt-legacy-mini")
    assert resolved == "marguerite-test-x"
    assert hit is True

    removed = client.delete("/api/commerce/admin/aliases/gpt-legacy-mini", headers=auth_headers)
    assert removed.status_code == 200


def test_plan_rights_reject_unknown_key(client, auth_headers):
    # 权益真源是 mt_feature_catalog；未登记的能力必须显式报错，不能静默写库。
    bad = client.put(
        "/api/commerce/admin/plans/cloud_free", json={"rights": ["workbench.chat", "nope.right"]},
        headers=auth_headers,
    )
    assert bad.status_code == 404
    assert bad.json()["code"] == "FEATURE_NOT_FOUND"
    # 恒禁用保留键不允许写进任何档位；它不是「可售权益」。
    disabled = client.put(
        "/api/commerce/admin/plans/cloud_free",
        json={"rights": ["workbench.chat", "support.commercial"]},
        headers=auth_headers,
    )
    assert disabled.status_code == 422, disabled.text
    assert disabled.json()["code"] == "FEATURE_ALWAYS_DISABLED"

    ok = client.put(
        "/api/commerce/admin/plans/cloud_free",
        json={"rights": ["workbench.chat", "market.private.read"]},
        headers=auth_headers,
    )
    assert ok.status_code == 200, ok.text
    # 写入走授权档，回读必须来自档位（features 与 rights 是同一份数据）。
    assert ok.json()["features"] == ["workbench.chat", "market.private.read"]
    assert ok.json()["rights"] == ok.json()["features"]
    assert ok.json()["features_source"] == "license_tiers.feature_keys_json"
    catalog_plan = next(
        item for item in client.get("/api/store/catalog").json()["plans"]
        if item["plan_code"] == "cloud_free"
    )
    assert catalog_plan["features"] == ["workbench.chat", "market.private.read"]


def test_tier_edit_propagates_to_plans_and_cache(client, auth_headers):
    """档位是唯一真源：改档位后公开目录、后台计划、计划缓存必须同时变。"""
    body = {
        "name": "企业（>20 人）",
        "price": None,
        "currency": "CNY",
        "scope": "organization",
        "features": ["小型组织档全部展示能力", "超过 20 名自然人成员"],
        # 只能加不能减：Enterprise 必须包含 Studio 的全部权益。
        "feature_keys": [
            "workbench.chat", "workbench.tools.shell", "workbench.export.pdf",
            "workbench.tools.browser", "workbench.models.premium", "workbench.agents.multi",
            "market.private.read", "market.private.download", "organization.workspace",
        ],
        "note": "按自然人成员数计，>20 人；仅作授权展示",
    }
    response = client.put("/api/admin/license-tiers/enterprise", json=body, headers=auth_headers)
    assert response.status_code == 200, response.text
    assert response.json()["feature_keys"] == body["feature_keys"]

    public = next(
        item for item in client.get("/api/store/catalog").json()["plans"]
        if item["plan_code"] == "cloud_enterprise"
    )
    assert public["features"] == body["feature_keys"]

    admin = next(
        item for item in client.get("/api/admin/billing/plans", headers=auth_headers).json()
        if item["code"] == "cloud_enterprise"
    )
    assert admin["features"] == body["feature_keys"]

    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        # features_json 只是派生缓存，必须与档位一致，不能留第二套答案。
        cached = connection.execute(
            "SELECT features_json FROM mt_plans WHERE code='cloud_enterprise'"
        ).fetchone()["features_json"]
    assert json.loads(cached) == body["feature_keys"]


def test_catalog_plans_read_mt_plans_and_follow_admin_edits(client, auth_headers):
    before = {item["plan_code"]: item for item in client.get("/api/store/catalog").json()["plans"]}
    assert set(before) == {
        "cloud_free", "cloud_starter", "cloud_pro", "cloud_team", "cloud_enterprise",
    }
    starter = before["cloud_starter"]
    # 额度单位必须显式返回，前端不再猜是原始 token 还是百万 token。
    assert starter["token_quota_unit"] == "token"
    assert starter["token_quota"] == 3_000_000
    assert starter["price"]["monthly_minor"] == 3900
    # 官网 CTA 依赖的历史 slug 仍然保留，真源编码在 plan_code。
    assert starter["code"] == "creator"

    updated = client.put("/api/admin/billing/plans/cloud_starter", headers=auth_headers, json={
        "price_minor": 2500, "active": True, "token_quota": 200,
        "features": ["workbench.chat"],
    })
    assert updated.status_code == 200, updated.text

    after = {item["plan_code"]: item for item in client.get("/api/store/catalog").json()["plans"]}
    assert after["cloud_starter"]["price"]["monthly_minor"] == 2500
    assert after["cloud_starter"]["token_quota"] == 200
    assert after["cloud_starter"]["token_quota_unit"] == "token"
    assert after["cloud_starter"]["features"] == ["workbench.chat"]

    admin_plans = {
        item["code"]: item for item in client.get("/api/admin/billing/plans", headers=auth_headers).json()
    }
    assert admin_plans["cloud_starter"]["token_quota"] == 200
    assert admin_plans["cloud_starter"]["token_quota_unit"] == "token"


def _seed_org(org_id: str, granted: int = 0) -> None:
    at = now_ms()
    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        connection.execute(
            "INSERT INTO mt_orgs(id,name,status,created_at_ms,updated_at_ms) VALUES(?,?, 'active',?,?)",
            (org_id, org_id, at, at),
        )
        connection.execute(
            """INSERT INTO mt_quota_balances
            (org_id,unit,period_start_ms,period_end_ms,granted,consumed,soft_limit,hard_limit,
             overage_policy,updated_at_ms)
            VALUES(?, 'token', ?, ?, ?, 0, ?, ?, 'reject', ?)""",
            (org_id, at - 1000, at + 86_400_000, granted, granted, granted, at),
        )
        connection.commit()


def test_pack_issue_is_idempotent_and_grants_tokens(client, auth_headers):
    _seed_org("org_pack_test")
    url = "/api/commerce/admin/packs/pack_standard/issue"
    body = {"org_id": "org_pack_test", "idempotency_key": "idem-pack-1", "note": "合同 A"}
    first = client.post(url, json=body, headers=auth_headers)
    assert first.status_code == 200, first.text
    result = first.json()
    assert result["duplicate"] is False
    assert result["quota"]["granted"] == 11_000_000

    second = client.post(url, json=body, headers=auth_headers)
    assert second.status_code == 200
    assert second.json()["duplicate"] is True
    assert second.json()["quota"]["granted"] == 11_000_000

    orders = client.get("/api/commerce/admin/orders?org_id=org_pack_test", headers=auth_headers).json()
    assert len(orders["data"]) == 1
    assert orders["data"][0]["status"] == "issued"

    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        ledger = connection.execute(
            "SELECT granted_delta FROM mt_quota_ledger WHERE org_id=? AND source_type='admin'",
            ("org_pack_test",),
        ).fetchall()
    assert [int(row["granted_delta"]) for row in ledger] == [11_000_000]


def test_pack_issue_requires_period(client, auth_headers):
    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        now = now_ms()
        connection.execute(
            "INSERT INTO mt_orgs(id,name,status,created_at_ms,updated_at_ms) VALUES('org_no_period','x','active',?,?)",
            (now, now),
        )
        connection.commit()
    response = client.post(
        "/api/commerce/admin/packs/pack_trial/issue",
        json={"org_id": "org_no_period"},
        headers=auth_headers,
    )
    assert response.status_code == 409
    assert response.json()["code"] == "QUOTA_PERIOD_MISSING"
