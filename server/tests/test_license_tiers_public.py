from __future__ import annotations

import json
import sqlite3

from app.db import sqlite_path

EXPECTED = {
    "personal_noncommercial": {
        "token_quota": 0, "rpm": 0, "max_concurrency": 0, "allowed_models": [],
        "asset_visibility": ["public"], "channel_scope": "none", "key_limit": 0, "price": 0,
    },
    "personal_commercial": {
        "token_quota": 3_000_000, "rpm": 60, "max_concurrency": 2,
        "allowed_models": ["marguerite-m-lite"],
        "asset_visibility": ["public", "private"], "channel_scope": "shared", "key_limit": 1, "price": 39,
    },
    "professional": {
        "token_quota": 8_000_000, "rpm": 120, "max_concurrency": 4,
        "allowed_models": ["marguerite-m-lite"],
        "asset_visibility": ["public", "private"], "channel_scope": "shared", "key_limit": 2, "price": 59,
    },
    "small_organization": {
        "token_quota": 40_000_000, "rpm": 300, "max_concurrency": 8, "allowed_models": ["*"],
        "asset_visibility": ["public", "private", "organization"], "channel_scope": "shared",
        "key_limit": 5, "price": 199,
    },
    "enterprise": {
        "token_quota": 200_000_000, "rpm": 600, "max_concurrency": 16, "allowed_models": ["*"],
        "asset_visibility": ["public", "private", "organization"], "channel_scope": "dedicated",
        "key_limit": -1, "price": None,
    },
}

KEYS = ("token_quota", "rpm", "max_concurrency", "allowed_models",
        "asset_visibility", "channel_scope", "key_limit")


def test_public_tiers_expose_all_seven_real_values(client):
    response = client.get("/api/license-tiers")
    assert response.status_code == 200, response.text
    tiers = {item["id"]: item for item in response.json()}
    assert list(tiers) == ["personal_noncommercial", "personal_commercial", "professional",
                          "small_organization", "enterprise"]

    database = sqlite_path(client.app.state.settings.database_url)
    with sqlite3.connect(database) as connection:
        connection.row_factory = sqlite3.Row
        plans = {row["tier_id"]: row for row in connection.execute(
            "SELECT code,tier_id,token_quota FROM mt_plans WHERE tier_id IS NOT NULL AND active=1")}
        for tier_id, expected in EXPECTED.items():
            tier = tiers[tier_id]
            for key in KEYS + ("price",):
                assert key in tier, (tier_id, key)
                assert tier[key] == expected[key], (tier_id, key, tier[key], expected[key])
            row = connection.execute("SELECT * FROM license_tiers WHERE id=?", (tier_id,)).fetchone()
            assert tier["rpm"] == row["rpm"]
            assert tier["max_concurrency"] == row["max_concurrency"]
            assert tier["allowed_models"] == json.loads(row["allowed_models_json"])
            assert tier["asset_visibility"] == json.loads(row["asset_visibility_json"])
            assert tier["channel_scope"] == row["channel_scope"]
            assert tier["key_limit"] == row["key_limit"]
            assert tier["plan_code"] == plans[tier_id]["code"]
            assert tier["token_quota"] == plans[tier_id]["token_quota"]
            assert tier["note"].strip(), tier_id


def test_null_price_and_contract_key_limit_are_not_coerced(client):
    tiers = {item["id"]: item for item in client.get("/api/license-tiers").json()}
    assert tiers["enterprise"]["price"] is None
    assert tiers["enterprise"]["key_limit"] == -1
    assert tiers["personal_noncommercial"]["price"] == 0
    assert tiers["personal_noncommercial"]["key_limit"] == 0


def test_broken_entitlement_column_fails_loudly(client):
    database = sqlite_path(client.app.state.settings.database_url)
    with sqlite3.connect(database) as connection:
        connection.execute("UPDATE license_tiers SET allowed_models_json='not-json' WHERE id='professional'")
        connection.commit()
    response = client.get("/api/license-tiers")
    assert response.status_code == 500, response.text
    assert response.json()["code"] == "TIER_ENTITLEMENT_INVALID"


def test_missing_plan_quota_fails_loudly(client):
    database = sqlite_path(client.app.state.settings.database_url)
    with sqlite3.connect(database) as connection:
        connection.execute("UPDATE mt_plans SET tier_id=NULL WHERE code='cloud_pro'")
        connection.commit()
    response = client.get("/api/license-tiers")
    assert response.status_code == 500, response.text
    assert response.json()["code"] == "TIER_ENTITLEMENT_MISSING"
