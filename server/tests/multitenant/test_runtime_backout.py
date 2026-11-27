from __future__ import annotations

import sqlite3

from fastapi.testclient import TestClient

from scripts.migrate import migrate

from .conftest import SERVER


def snapshot(database_url: str):
    path = database_url.removeprefix("sqlite:///")
    with sqlite3.connect(path) as connection:
        tables = {row[0] for row in connection.execute("SELECT name FROM sqlite_master WHERE type='table' AND name LIKE 'mt_%'")}
        versions = connection.execute("SELECT COUNT(*) FROM mt_schema_migrations").fetchone()[0]
        plans = connection.execute("SELECT COUNT(*) FROM mt_plans").fetchone()[0]
        users = connection.execute("SELECT COUNT(*) FROM mt_users").fetchone()[0]
    return tables, versions, plans, users


def test_mount_switch_backout_preserves_tables_and_data(mt_client, monkeypatch):
    registered = mt_client.post("/api/v1/auth/register", json={
        "email": "backout@example.invalid", "password": "correct horse battery",
        "org_name": "Backout", "device_name": "pytest",
        "agreements": [
            {"code": item["code"], "version": item["version"]}
            for item in mt_client.get("/api/eco/agreements?context=register").json()["items"]
        ],
    })
    assert registered.status_code == 201, registered.text
    database_url = mt_client.app.state.settings.database_url
    before = snapshot(database_url)
    assert before[0]
    assert before[2] >= 1
    assert before[3] == 1

    migrate(database_url, SERVER / "db" / "schema.sql", SERVER / "db" / "seed.sql")
    migrate(database_url, SERVER / "db" / "schema.sql", SERVER / "db" / "seed.sql")
    assert snapshot(database_url) == before

    monkeypatch.setenv("MARGUERITE_MULTITENANT_ENABLED", "false")
    from app.main import create_app

    with TestClient(create_app(), base_url="http://127.0.0.1") as disabled:
        assert disabled.get("/api/health").status_code == 200
        response = disabled.post("/api/v1/auth/register", json={})
        assert response.status_code == 404
        assert snapshot(database_url) == before

    monkeypatch.setenv("MARGUERITE_MULTITENANT_ENABLED", "true")
    with TestClient(create_app(), base_url="http://127.0.0.1") as enabled:
        resumed = enabled.get("/api/v1/auth/me")
        assert resumed.status_code == 401
        assert resumed.json()["code"] == "UNAUTHORIZED"
