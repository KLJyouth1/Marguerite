from __future__ import annotations

import json
import sqlite3

from app.db import connect, sqlite_path
from app.license_tiers_export import main as export_main
from app.storage import export_license_tiers

EXPECTED_IDS = ["personal_noncommercial", "personal_commercial", "professional",
                "small_organization", "enterprise"]


def database_url(client) -> str:
    return client.app.state.settings.database_url


def database_of(client):
    return sqlite_path(database_url(client))


def test_export_is_deterministic_and_matches_database(client, tmp_path):
    path = tmp_path / "license-tiers.json"
    with connect(database_url(client)) as connection:
        export_license_tiers(connection, path)
        first = path.read_bytes()
        export_license_tiers(connection, path)
        second = path.read_bytes()
        rows = {row["id"]: row for row in connection.execute("SELECT * FROM license_tiers")}
    assert first == second, "同一数据库两次导出字节应完全一致"

    payload = json.loads(first)
    assert [item["id"] for item in payload] == EXPECTED_IDS
    assert [item["price"] for item in payload] == [0, 39, 59, 199, None]
    assert all(isinstance(item["price"], int) for item in payload[:4])
    assert payload[4]["price"] is None
    assert [(item["min_members"], item["max_members"]) for item in payload] == [
        (None, None), (None, None), (None, None), (1, 20), (21, None),
    ]
    for item in payload:
        assert "只读导出物" in item["_readme"] and "禁止手改" in item["_readme"]
        assert item["note"].strip(), item["id"]
        row = rows[item["id"]]
        assert item["name"] == row["name"]
        assert item["note"] == row["note"]
        assert item["min_members"] == row["min_members"]
        assert item["max_members"] == row["max_members"]
        assert item["rpm"] == row["rpm"]
        assert item["max_concurrency"] == row["max_concurrency"]
        assert item["channel_scope"] == row["channel_scope"]
        assert item["key_limit"] == row["key_limit"]
        assert item["allowed_models"] == json.loads(row["allowed_models_json"])
        assert item["asset_visibility"] == json.loads(row["asset_visibility_json"])


def test_export_entitlements_match_api_projection(client, tmp_path):
    """导出物与 /api/license-tiers 必须来自同一组装逻辑：7 项权益逐档相等。"""
    path = tmp_path / "license-tiers.json"
    with connect(database_url(client)) as connection:
        export_license_tiers(connection, path)
    payload = {item["id"]: item for item in json.loads(path.read_bytes())}
    api = {item["id"]: item for item in client.get("/api/license-tiers").json()}
    assert set(payload) == set(api) == set(EXPECTED_IDS)
    pairs = {
        "quota": "token_quota", "rpm": "rpm", "max_concurrency": "max_concurrency",
        "allowed_models": "allowed_models", "asset_visibility": "asset_visibility",
        "channel_scope": "channel_scope", "key_limit": "key_limit",
    }
    for tier_id, item in payload.items():
        for exported_key, api_key in pairs.items():
            assert item[exported_key] == api[tier_id][api_key], (tier_id, exported_key)
        assert item["price"] == api[tier_id]["price"]
    assert payload["enterprise"]["price"] is None, "企业档价格待定必须是 null"
    assert payload["enterprise"]["key_limit"] == -1
    assert payload["personal_noncommercial"]["quota"] == 0


def test_export_refuses_invalid_entitlement_json(client, tmp_path):
    path = tmp_path / "license-tiers.json"
    with sqlite3.connect(database_of(client)) as connection:
        connection.execute("UPDATE license_tiers SET allowed_models_json='not-json' WHERE id='personal_commercial'")
        connection.commit()
    try:
        with connect(database_url(client)) as connection:
            export_license_tiers(connection, path)
        raise AssertionError("权益字段 JSON 损坏必须报错")
    except Exception as exc:  # ApiError：TIER_ENTITLEMENT_INVALID
        assert "allowed_models_json" in str(exc)
    assert not path.exists(), "校验失败不得写盘"


def test_export_refuses_wrong_entitlement_type(client, tmp_path):
    path = tmp_path / "license-tiers.json"
    with sqlite3.connect(database_of(client)) as connection:
        connection.execute("UPDATE license_tiers SET rpm='abc' WHERE id='professional'")
        connection.commit()
    try:
        with connect(database_url(client)) as connection:
            export_license_tiers(connection, path)
        raise AssertionError("权益字段类型不符必须报错")
    except Exception as exc:
        assert "rpm" in str(exc)
    assert not path.exists()


def test_export_refuses_missing_tier_without_writing(client, tmp_path):
    path = tmp_path / "license-tiers.json"
    with sqlite3.connect(database_of(client)) as connection:
        connection.execute("DELETE FROM license_tiers WHERE id='professional'")
        connection.commit()
    try:
        with connect(database_url(client)) as connection:
            export_license_tiers(connection, path)
        raise AssertionError("缺档必须报错")
    except ValueError as exc:
        assert "档位" in str(exc)
    assert not path.exists(), "校验失败不得写盘"


def test_export_refuses_extra_tier(client, tmp_path):
    path = tmp_path / "license-tiers.json"
    with sqlite3.connect(database_of(client)) as connection:
        connection.execute(
            """INSERT INTO license_tiers(id,name,price_cents,currency,scope,features_json,note,sort_order)
            VALUES('bogus','多余档位',100,'CNY','individual','[]','测试',99)"""
        )
        connection.commit()
    try:
        with connect(database_url(client)) as connection:
            export_license_tiers(connection, path)
        raise AssertionError("多档必须报错")
    except ValueError as exc:
        assert "多" in str(exc)
    assert not path.exists()


def test_export_refuses_wrong_price_type(client, tmp_path):
    path = tmp_path / "license-tiers.json"
    with sqlite3.connect(database_of(client)) as connection:
        connection.execute("UPDATE license_tiers SET price_cents='abc' WHERE id='personal_commercial'")
        connection.commit()
    try:
        with connect(database_url(client)) as connection:
            export_license_tiers(connection, path)
        raise AssertionError("价格类型不符必须报错")
    except ValueError as exc:
        assert "price_cents" in str(exc)
    assert not path.exists()


def test_cli_is_idempotent(client, tmp_path, monkeypatch):
    path = tmp_path / "cli-license-tiers.json"
    monkeypatch.setenv("DATABASE_URL", client.app.state.settings.database_url)
    monkeypatch.setenv("LICENSE_TIERS_JSON_FILE", str(path))
    assert export_main() == 0
    first = path.read_bytes()
    assert export_main() == 0
    assert path.read_bytes() == first
    assert [item["id"] for item in json.loads(first)] == EXPECTED_IDS
