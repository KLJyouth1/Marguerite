from __future__ import annotations

from app.db import connect
from app.desktop_license import token_hash

RAW_TOKEN = "desktop-heartbeat-token-0123456789abcdef"


def database_url(client) -> str:
    return client.app.state.settings.database_url


def seed_device(client) -> None:
    with connect(database_url(client)) as connection:
        connection.execute(
            "INSERT INTO license_users (id,email,password_hash,created_at) VALUES (?,?,?,?)",
            ("heartbeat-user", "heartbeat@example.com", None, "2026-11-21T10:00:00+08:00"),
        )
        connection.execute(
            "INSERT INTO licenses (id,user_id,tier_id,status,activated_at,source) "
            "VALUES (?,?,?,'active',?,'manual')",
            ("heartbeat-license", "heartbeat-user", "personal_noncommercial",
             "2026-11-21T10:00:00+08:00"),
        )
        connection.execute(
            "INSERT INTO activation_tokens (id,user_id,created_at,revoked_at) VALUES (?,?,?,NULL)",
            (token_hash(RAW_TOKEN), "heartbeat-user", "2026-11-21T10:00:00+08:00"),
        )
        connection.execute(
            "INSERT INTO desktop_devices "
            "(id,user_id,org_id,license_user_id,device_name,activation_token_id,"
            " created_at_ms,last_seen_at_ms,revoked_at_ms) VALUES (?,?,?,?,?,?,?,?,NULL)",
            ("heartbeat-device", "heartbeat-user", "heartbeat-org", "heartbeat-user",
             "Old name", token_hash(RAW_TOKEN), 1_700_000_000_000, 1),
        )
        connection.commit()


def test_heartbeat_updates_only_the_bound_device(client):
    seed_device(client)
    response = client.post(
        "/api/license/desktop/heartbeat",
        headers={"Authorization": f"Bearer {RAW_TOKEN}"},
        json={"client_name": "Marguerite Desktop"},
    )
    assert response.status_code == 200, response.text
    body = response.json()
    assert body["device_id"] == "heartbeat-device"
    assert body["state"] == "online"
    assert body["last_seen_at_ms"] > 1

    with connect(database_url(client)) as connection:
        row = connection.execute(
            "SELECT device_name,last_seen_at_ms,revoked_at_ms FROM desktop_devices WHERE id=?",
            ("heartbeat-device",),
        ).fetchone()
    assert row["device_name"] == "Marguerite Desktop"
    assert row["last_seen_at_ms"] == body["last_seen_at_ms"]
    assert row["revoked_at_ms"] is None


def test_device_code_on_loopback_uses_the_local_origin(client):
    response = client.post(
        "/api/license/device/start",
        headers={"host": "127.0.0.1:8790"},
        json={"client_name": "Marguerite Desktop"},
    )
    assert response.status_code == 200, response.text
    payload = response.json()
    assert payload["verification_uri_complete"].startswith("http://127.0.0.1:8790/account/")
    assert "example.invalid" not in payload["verification_uri_complete"]


def test_heartbeat_rejects_unknown_or_revoked_tokens(client):
    seed_device(client)
    with connect(database_url(client)) as connection:
        connection.execute(
            "UPDATE desktop_devices SET revoked_at_ms=? WHERE id=?",
            (1_700_000_100_000, "heartbeat-device"),
        )
        connection.commit()
    response = client.post(
        "/api/license/desktop/heartbeat",
        headers={"Authorization": f"Bearer {RAW_TOKEN}"},
        json={},
    )
    assert response.status_code == 401
    assert response.json()["code"] == "DESKTOP_DEVICE_NOT_BOUND"
