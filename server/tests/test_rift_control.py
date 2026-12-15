"""裂隙行动（RIFT STRIKE）官网管控 API 契约测试。

全部用例走真实 FastAPI 应用与 TestClient，复用 conftest 的临时 SQLite 库与
官网既有账号（device code 流程）和积分对局接口，不触碰 server/data/site.db。
"""
from __future__ import annotations

import base64
import hashlib
import json
import os
from pathlib import Path
import sqlite3

import pytest
from cryptography.exceptions import InvalidSignature
from cryptography.hazmat.primitives import serialization
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PublicKey
from cryptography.hazmat.primitives.serialization import Encoding, PublicFormat

PASSWORD = "correct horse battery"


@pytest.fixture(autouse=True)
def rift_signing_key_env(tmp_path: Path, monkeypatch: pytest.MonkeyPatch):
    """每个测试用独立临时私钥文件，避免写入仓库 server/data 或污染其他用例。"""
    key_path = tmp_path / "keys" / "rift-ed25519.pem"
    monkeypatch.setenv("RIFT_SIGNING_KEY_FILE", str(key_path))
    monkeypatch.delenv("RIFT_SIGNING_KEY_ID", raising=False)
    return key_path


def _db_path(client) -> str:
    return client.app.state.settings.database_url.removeprefix("sqlite:///")


def _register_and_device_token(client, email: str = "rift-player@example.com") -> dict:
    """注册官方账号并通过 device code 流程换取 Bearer access token。"""
    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    registered = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": "Rift Player Org",
        "device_name": "pytest", "agreements": agreements,
    })
    assert registered.status_code == 201, registered.text
    identity = registered.json()
    csrf = identity["csrf_token"]
    org_id = identity["memberships"][0]["org_id"]

    challenge = client.post("/api/v1/auth/device/code", json={}).json()
    approved = client.post("/api/v1/auth/device/verify", json={
        "user_code": challenge["user_code"], "org_id": org_id, "action": "approve",
    }, headers={"X-CSRF-Token": csrf})
    assert approved.status_code == 200, approved.text
    token_response = client.post("/api/v1/auth/device/token", json={
        "device_code": challenge["device_code"],
    })
    assert token_response.status_code == 200, token_response.text
    tokens = token_response.json()
    assert tokens["access_token"]
    return {
        "token": tokens["access_token"],
        "headers": {"Authorization": f"Bearer {tokens['access_token']}"},
        "user_id": identity["user"]["id"],
        "org_id": org_id,
        "identity": identity,
    }


def _accept_game_agreements(client, headers: dict) -> list[dict]:
    items = client.get("/api/eco/agreements?context=game").json()["items"]
    accepted = client.post("/api/eco/agreements/accept", headers=headers, json={
        "context": "game",
        "agreements": [{"code": item["code"], "version": item["version"]} for item in items],
    })
    assert accepted.status_code == 200, accepted.text
    return [{"code": item["code"], "version": item["version"]} for item in accepted.json()["accepted"]]


def _enter_desert(client, headers: dict, agreements: list[dict]):
    return client.post("/api/eco/games/enter", headers=headers, json={
        "map": "desert", "tier": "scout", "agreements": agreements,
    })


def _settle_run(client, headers: dict, enter_payload: dict):
    return client.post("/api/eco/games/settle", headers=headers, json={
        "run_id": enter_payload["run_id"], "proof": enter_payload["proof"],
        "kills": 10, "headshots": 2, "loot_value": 5000,
        "duration_seconds": 300, "extracted": True, "integrity_score": 98,
    })


def _pubkey(client) -> tuple[Ed25519PublicKey, str, dict]:
    response = client.get("/api/v1/rift/pubkey")
    assert response.status_code == 200, response.text
    assert response.headers.get("cache-control") == "no-store"
    info = response.json()
    raw = base64.b64decode(info["public_key_b64"])
    pem_key = serialization.load_pem_public_key(info["public_key_pem"].encode("ascii"))
    public_key = Ed25519PublicKey.from_public_bytes(raw)
    assert pem_key.public_bytes(Encoding.Raw, PublicFormat.Raw) == raw
    return public_key, info["key_id"], info


def _verify_envelope(envelope: dict, public_key: Ed25519PublicKey, key_id: str) -> bytes:
    assert set(envelope) == {"payload", "alg", "key_id", "signature"}
    assert envelope["alg"] == "ed25519"
    assert envelope["key_id"] == key_id
    canonical = json.dumps(
        envelope["payload"], sort_keys=True, separators=(",", ":"), ensure_ascii=False,
    ).encode("utf-8")
    public_key.verify(base64.b64decode(envelope["signature"]), canonical)
    return canonical


# ---------------------------------------------------------------------------
# a. device-code 登录 + Ed25519 签名 / 验签 / 篡改失败 / 公钥一致
# ---------------------------------------------------------------------------

def test_signed_control_payloads_device_flow_and_key_persistence(client, auth_headers, rift_signing_key_env):
    player = _register_and_device_token(client, "rift-sig@example.com")
    headers = player["headers"]

    public_key, key_id, pubkey_info = _pubkey(client)
    raw_public = base64.b64decode(pubkey_info["public_key_b64"])
    assert key_id == hashlib.sha256(raw_public).hexdigest()[:16]
    assert pubkey_info["alg"] == "ed25519"

    key_file: Path = rift_signing_key_env
    assert key_file.is_file()
    pem_bytes = key_file.read_bytes()
    private_key = serialization.load_pem_private_key(pem_bytes, password=None)
    derived_public = private_key.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)
    assert derived_public == raw_public
    if os.name == "posix":
        assert key_file.stat().st_mode & 0o077 == 0
    # 再次请求公钥保持一致（同一把密钥）
    assert client.get("/api/v1/rift/pubkey").json()["key_id"] == key_id

    rules_response = client.get("/api/v1/rift/rules", headers=headers)
    assert rules_response.status_code == 200, rules_response.text
    assert rules_response.headers.get("cache-control") == "no-store"
    rules = rules_response.json()
    _verify_envelope(rules, public_key, key_id)
    payload = rules["payload"]
    assert payload["rules_version"] == 1
    assert payload["kill_switch"] is False
    assert payload["allowed_maps"] == ["desert", "spacebase"]
    assert payload["allowed_tiers"] == ["scout", "raid", "abyss"]
    assert payload["notice"] == "官网管控已连接"
    assert payload["anti_cheat"] == {"min_integrity_score": 60, "max_kills_per_min": 10}

    manifest_response = client.get("/api/v1/rift/manifest", headers=headers)
    assert manifest_response.status_code == 200, manifest_response.text
    assert manifest_response.headers.get("cache-control") == "no-store"
    manifest = manifest_response.json()
    _verify_envelope(manifest, public_key, key_id)
    manifest_payload = manifest["payload"]
    assert manifest_payload["game"] == "RiftStrike"
    assert manifest_payload["title"] == "裂隙行动"
    assert manifest_payload["platform"] == "windows-x64"
    assert manifest_payload["desktop_only"] is True
    assert manifest_payload["client_version"] == "1.0.0"
    assert manifest_payload["channel"] == "desktop"
    assert manifest_payload["download_path"] == "/downloads/RiftStrikeUE5_1.0.0_x64-win64.zip"
    assert manifest_payload["rules_endpoint"] == "/api/v1/rift/rules"
    assert manifest_payload["manifest_endpoint"] == "/api/v1/rift/manifest"
    assert manifest_payload["rules_version"] == 1
    assert manifest_payload["generated_at"]

    # 篡改 payload 后签名必须验签失败
    tampered = json.loads(json.dumps(rules["payload"]))
    tampered["kill_switch"] = True
    tampered_bytes = json.dumps(
        tampered, sort_keys=True, separators=(",", ":"), ensure_ascii=False,
    ).encode("utf-8")
    with pytest.raises(InvalidSignature):
        public_key.verify(base64.b64decode(rules["signature"]), tampered_bytes)


# ---------------------------------------------------------------------------
# b. 官方积分闭环 + rift 审计/遥测
# ---------------------------------------------------------------------------

def test_end_to_end_points_and_rift_user_endpoints(client):
    player = _register_and_device_token(client, "rift-e2e@example.com")
    headers = player["headers"]

    wallet_before = client.get("/api/eco/wallet", headers=headers)
    assert wallet_before.status_code == 200, wallet_before.text
    points_before = wallet_before.json()["points"]
    assert points_before == 0

    maps = client.get("/api/eco/games/maps", headers=headers)
    assert maps.status_code == 200, maps.text
    map_codes = {item["code"] for item in maps.json()["maps"]}
    assert {"desert", "spacebase"} <= map_codes

    agreements = _accept_game_agreements(client, headers)
    entered = _enter_desert(client, headers, agreements)
    assert entered.status_code == 201, entered.text
    run = entered.json()
    assert run["run_id"]
    assert run["proof"]

    settled = _settle_run(client, headers, run)
    assert settled.status_code == 200, settled.text
    settled_payload = settled.json()
    assert settled_payload["result"] == "settled"
    assert settled_payload["points_awarded"] > 0

    wallet_after = client.get("/api/eco/wallet", headers=headers).json()
    assert wallet_after["points"] == points_before + settled_payload["points_awarded"]
    assert wallet_after["points"] > 0

    history = client.get("/api/eco/games/history", headers=headers)
    assert history.status_code == 200, history.text
    history_items = history.json()["items"]
    assert any(
        item["id"] == run["run_id"] and item["result"] == "settled" and item["map"] == "desert"
        for item in history_items
    )

    audit = client.post(
        "/api/v1/rift/audit",
        headers={**headers, "Idempotency-Key": "audit-e2e-settled-1"},
        json={
            "action": "game_settled", "run_id": run["run_id"],
            "detail": {"points_awarded": settled_payload["points_awarded"]},
        },
    )
    assert audit.status_code == 200, audit.text
    assert audit.headers.get("cache-control") == "no-store"
    assert audit.json()["recorded"] is True
    assert audit.json()["duplicate"] is False
    assert audit.json()["audit_id"]

    telemetry = client.post(
        "/api/v1/rift/telemetry",
        headers={**headers, "Idempotency-Key": "tel-e2e-start-1"},
        json={
            "event": "client_started", "run_id": run["run_id"],
            "payload": {"fps": 60, "map": "desert"},
        },
    )
    assert telemetry.status_code == 200, telemetry.text
    assert telemetry.headers.get("cache-control") == "no-store"
    assert telemetry.json()["accepted"] is True
    assert telemetry.json()["duplicate"] is False
    assert telemetry.json()["telemetry_id"]

    # DB 回读：审计与遥测行真实落库
    with sqlite3.connect(_db_path(client)) as connection:
        audit_row = connection.execute(
            "SELECT user_id, action, run_id, detail_json FROM rift_audit WHERE id=?",
            (audit.json()["audit_id"],),
        ).fetchone()
        telemetry_row = connection.execute(
            "SELECT user_id, event, run_id, payload_json FROM rift_telemetry WHERE id=?",
            (telemetry.json()["telemetry_id"],),
        ).fetchone()
    assert audit_row is not None
    assert audit_row[0] == player["user_id"]
    assert audit_row[1] == "game_settled"
    assert audit_row[2] == run["run_id"]
    assert json.loads(audit_row[3])["points_awarded"] == settled_payload["points_awarded"]
    assert telemetry_row is not None
    assert telemetry_row[0] == player["user_id"]
    assert telemetry_row[1] == "client_started"
    assert telemetry_row[2] == run["run_id"]
    assert json.loads(telemetry_row[3]) == {"fps": 60, "map": "desert"}


# ---------------------------------------------------------------------------
# c. kill switch
# ---------------------------------------------------------------------------

def test_kill_switch_blocks_enter_and_preserves_wallet(client, auth_headers):
    player = _register_and_device_token(client, "rift-kill@example.com")
    headers = player["headers"]
    agreements = _accept_game_agreements(client, headers)
    wallet_before = client.get("/api/eco/wallet", headers=headers).json()["points"]

    public_key, key_id, _ = _pubkey(client)
    overview = client.get("/api/v1/rift/admin/overview", headers=auth_headers)
    assert overview.status_code == 200, overview.text
    assert overview.headers.get("cache-control") == "no-store"
    assert overview.json()["rules_version"] == 1
    _verify_envelope(overview.json()["rules"], public_key, key_id)
    _verify_envelope(overview.json()["manifest"], public_key, key_id)

    toggled = client.put("/api/v1/rift/admin/rules", headers=auth_headers, json={
        "expected_version": 1, "kill_switch": True,
    })
    assert toggled.status_code == 200, toggled.text
    assert toggled.headers.get("cache-control") == "no-store"
    envelope = toggled.json()
    _verify_envelope(envelope, public_key, key_id)
    assert envelope["payload"]["kill_switch"] is True
    assert envelope["payload"]["rules_version"] == 2

    live_rules = client.get("/api/v1/rift/rules", headers=headers)
    assert live_rules.status_code == 200, live_rules.text
    _verify_envelope(live_rules.json(), public_key, key_id)
    assert live_rules.json()["payload"]["kill_switch"] is True
    assert live_rules.json()["payload"]["rules_version"] == 2

    blocked = _enter_desert(client, headers, agreements)
    assert blocked.status_code == 423, blocked.text
    assert blocked.json()["code"] == "RIFT_CONTROL_KILL_SWITCH"
    assert blocked.json()["error"] == "官方已暂停裂隙行动入场"
    wallet_after = client.get("/api/eco/wallet", headers=headers).json()["points"]
    assert wallet_after == wallet_before

    with sqlite3.connect(_db_path(client)) as connection:
        row = connection.execute(
            "SELECT rules_version, rules_json, updated_by FROM rift_control_state WHERE id='global'"
        ).fetchone()
    assert row is not None
    assert row[0] == 2
    assert json.loads(row[1])["kill_switch"] is True
    assert row[2] == "bearer"

    restored = client.put("/api/v1/rift/admin/rules", headers=auth_headers, json={
        "expected_version": 2, "kill_switch": False,
    })
    assert restored.status_code == 200, restored.text
    assert restored.json()["payload"]["kill_switch"] is False
    assert restored.json()["payload"]["rules_version"] == 3
    _verify_envelope(restored.json(), public_key, key_id)

    allowed = _enter_desert(client, headers, agreements)
    assert allowed.status_code == 201, allowed.text


# ---------------------------------------------------------------------------
# d. 地图白名单限制
# ---------------------------------------------------------------------------

def test_allowed_map_restriction_blocks_desert_and_allows_spacebase(client, auth_headers):
    player = _register_and_device_token(client, "rift-map@example.com")
    headers = player["headers"]
    agreements = _accept_game_agreements(client, headers)

    # 先用默认允许的 desert/scout 赚取进入 spacebase 所需的积分（入场 50）。
    entered = _enter_desert(client, headers, agreements)
    assert entered.status_code == 201, entered.text
    settled = _settle_run(client, headers, entered.json())
    assert settled.status_code == 200, settled.text
    assert settled.json()["points_awarded"] >= 50
    points_before = client.get("/api/eco/wallet", headers=headers).json()["points"]
    assert points_before >= 50

    public_key, key_id, _ = _pubkey(client)
    updated = client.put("/api/v1/rift/admin/rules", headers=auth_headers, json={
        "expected_version": 1, "allowed_maps": ["spacebase"],
    })
    assert updated.status_code == 200, updated.text
    _verify_envelope(updated.json(), public_key, key_id)
    assert updated.json()["payload"]["allowed_maps"] == ["spacebase"]
    assert updated.json()["payload"]["rules_version"] == 2

    live_rules = client.get("/api/v1/rift/rules", headers=headers).json()
    _verify_envelope(live_rules, public_key, key_id)
    assert live_rules["payload"]["allowed_maps"] == ["spacebase"]

    blocked = _enter_desert(client, headers, agreements)
    assert blocked.status_code == 403, blocked.text
    assert blocked.json()["code"] == "RIFT_CONTROL_MAP_BLOCKED"
    assert blocked.json()["error"] == "官方规则未开放该行动"
    assert client.get("/api/eco/wallet", headers=headers).json()["points"] == points_before

    allowed = client.post("/api/eco/games/enter", headers=headers, json={
        "map": "spacebase", "tier": "scout", "agreements": agreements,
    })
    assert allowed.status_code == 201, allowed.text
    assert allowed.json()["rule"]["code"] == "spacebase"
    assert allowed.json()["rule"]["tier"] == "scout"
    assert allowed.json()["entry_points"] == 50
    assert client.get("/api/eco/wallet", headers=headers).json()["points"] == points_before - 50


# ---------------------------------------------------------------------------
# e. 幂等：缺失/重放/冲突/跨用户独立
# ---------------------------------------------------------------------------

def test_idempotency_for_audit_and_telemetry(client):
    player1 = _register_and_device_token(client, "rift-idem1@example.com")
    headers1 = player1["headers"]
    player2 = _register_and_device_token(client, "rift-idem2@example.com")
    headers2 = player2["headers"]

    # Idempotency-Key 必填与长度校验
    missing = client.post("/api/v1/rift/audit", headers=headers1, json={"action": "client_started"})
    assert missing.status_code == 400, missing.text
    assert missing.json()["code"] == "RIFT_IDEMPOTENCY_REQUIRED"
    too_long = client.post(
        "/api/v1/rift/audit",
        headers={**headers1, "Idempotency-Key": "k" * 121},
        json={"action": "client_started"},
    )
    assert too_long.status_code == 400, too_long.text
    assert too_long.json()["code"] == "RIFT_IDEMPOTENCY_REQUIRED"

    first = client.post(
        "/api/v1/rift/audit",
        headers={**headers1, "Idempotency-Key": "idem-audit-1"},
        json={"action": "client_started", "run_id": "run-x", "detail": {"a": 1}},
    )
    assert first.status_code == 200, first.text
    assert first.json()["duplicate"] is False
    audit_id = first.json()["audit_id"]

    replay = client.post(
        "/api/v1/rift/audit",
        headers={**headers1, "Idempotency-Key": "idem-audit-1"},
        json={"action": "client_started", "run_id": "run-x", "detail": {"a": 2}},
    )
    assert replay.status_code == 200, replay.text
    assert replay.json()["duplicate"] is True
    assert replay.json()["recorded"] is True
    assert replay.json()["audit_id"] == audit_id
    assert replay.json()["created_at"] == first.json()["created_at"]

    conflict = client.post(
        "/api/v1/rift/audit",
        headers={**headers1, "Idempotency-Key": "idem-audit-1"},
        json={"action": "client_exit"},
    )
    assert conflict.status_code == 409, conflict.text
    assert conflict.json()["code"] == "RIFT_IDEMPOTENCY_CONFLICT"

    other_user = client.post(
        "/api/v1/rift/audit",
        headers={**headers2, "Idempotency-Key": "idem-audit-1"},
        json={"action": "client_started"},
    )
    assert other_user.status_code == 200, other_user.text
    assert other_user.json()["duplicate"] is False
    assert other_user.json()["audit_id"] != audit_id

    with sqlite3.connect(_db_path(client)) as connection:
        assert connection.execute(
            "SELECT COUNT(*) FROM rift_audit WHERE user_id=? AND idem_key=?",
            (player1["user_id"], "idem-audit-1"),
        ).fetchone()[0] == 1
        assert connection.execute(
            "SELECT COUNT(*) FROM rift_audit WHERE idem_key=?", ("idem-audit-1",),
        ).fetchone()[0] == 2

    # 遥测幂等
    missing_tel = client.post(
        "/api/v1/rift/telemetry", headers=headers1, json={"event": "heartbeat"},
    )
    assert missing_tel.status_code == 400, missing_tel.text
    assert missing_tel.json()["code"] == "RIFT_IDEMPOTENCY_REQUIRED"

    tel_first = client.post(
        "/api/v1/rift/telemetry",
        headers={**headers1, "Idempotency-Key": "idem-tel-1"},
        json={"event": "heartbeat", "payload": {"v": 1}},
    )
    assert tel_first.status_code == 200, tel_first.text
    assert tel_first.json()["duplicate"] is False
    telemetry_id = tel_first.json()["telemetry_id"]

    tel_replay = client.post(
        "/api/v1/rift/telemetry",
        headers={**headers1, "Idempotency-Key": "idem-tel-1"},
        json={"event": "heartbeat", "payload": {"v": 2}},
    )
    assert tel_replay.status_code == 200, tel_replay.text
    assert tel_replay.json()["duplicate"] is True
    assert tel_replay.json()["telemetry_id"] == telemetry_id

    tel_conflict = client.post(
        "/api/v1/rift/telemetry",
        headers={**headers1, "Idempotency-Key": "idem-tel-1"},
        json={"event": "client_exit"},
    )
    assert tel_conflict.status_code == 409, tel_conflict.text
    assert tel_conflict.json()["code"] == "RIFT_IDEMPOTENCY_CONFLICT"

    tel_other = client.post(
        "/api/v1/rift/telemetry",
        headers={**headers2, "Idempotency-Key": "idem-tel-1"},
        json={"event": "heartbeat"},
    )
    assert tel_other.status_code == 200, tel_other.text
    assert tel_other.json()["duplicate"] is False
    assert tel_other.json()["telemetry_id"] != telemetry_id

    with sqlite3.connect(_db_path(client)) as connection:
        assert connection.execute(
            "SELECT COUNT(*) FROM rift_telemetry WHERE user_id=? AND idem_key=?",
            (player1["user_id"], "idem-tel-1"),
        ).fetchone()[0] == 1


# ---------------------------------------------------------------------------
# f. 遥测脱敏 / 超限 / 限流 / 无效动作 / 未登录
# ---------------------------------------------------------------------------

def test_telemetry_redaction_oversize_and_invalid_input(client):
    player = _register_and_device_token(client, "rift-tel@example.com")
    headers = player["headers"]

    payload = {
        "fps": 59,
        "password": "SECRET-PASSWORD-VALUE",
        "passwd": "SECRET-PASSWD-VALUE",
        "token": "SECRET-TOKEN-VALUE",
        "access_token": "SECRET-ACCESS-VALUE",
        "refresh_token": "SECRET-REFRESH-VALUE",
        "authorization": "Bearer SECRET-AUTH-VALUE",
        "cookie": "SECRET-COOKIE-VALUE",
        "email": "secret-email@example.com",
        "phone": "SECRET-PHONE-VALUE",
        "secret": "SECRET-SECRET-VALUE",
        "nested": {
            "Password": "SECRET-CASE-VALUE",
            "user": "alice",
            "items": [{"token": "SECRET-NESTED-TOKEN", "ok": 1}],
        },
    }
    response = client.post(
        "/api/v1/rift/telemetry",
        headers={**headers, "Idempotency-Key": "tel-redact-1"},
        json={"event": "client_exit", "payload": payload},
    )
    assert response.status_code == 200, response.text
    telemetry_id = response.json()["telemetry_id"]

    with sqlite3.connect(_db_path(client)) as connection:
        raw = connection.execute(
            "SELECT payload_json FROM rift_telemetry WHERE id=?", (telemetry_id,),
        ).fetchone()[0]
    for secret in (
        "SECRET-PASSWORD-VALUE", "SECRET-PASSWD-VALUE", "SECRET-TOKEN-VALUE",
        "SECRET-ACCESS-VALUE", "SECRET-REFRESH-VALUE", "SECRET-AUTH-VALUE",
        "SECRET-COOKIE-VALUE", "secret-email@example.com", "SECRET-PHONE-VALUE",
        "SECRET-SECRET-VALUE", "SECRET-CASE-VALUE", "SECRET-NESTED-TOKEN",
    ):
        assert secret not in raw
    stored = json.loads(raw)
    assert stored == {
        "fps": 59,
        "nested": {"user": "alice", "items": [{"ok": 1}]},
    }

    oversized = client.post(
        "/api/v1/rift/telemetry",
        headers={**headers, "Idempotency-Key": "tel-big-1"},
        json={"event": "huge", "payload": {"blob": "x" * 9000}},
    )
    assert oversized.status_code == 413, oversized.text
    assert oversized.json()["code"] == "RIFT_TELEMETRY_TOO_LARGE"
    with sqlite3.connect(_db_path(client)) as connection:
        assert connection.execute(
            "SELECT COUNT(*) FROM rift_telemetry WHERE event='huge'"
        ).fetchone()[0] == 0

    invalid_action = client.post(
        "/api/v1/rift/audit",
        headers={**headers, "Idempotency-Key": "audit-bad-1"},
        json={"action": "definitely_not_allowed"},
    )
    assert invalid_action.status_code == 422, invalid_action.text

    invalid_event = client.post(
        "/api/v1/rift/telemetry",
        headers={**headers, "Idempotency-Key": "tel-bad-1"},
        json={"event": ""},
    )
    assert invalid_event.status_code == 422, invalid_event.text

    too_long_detail = client.post(
        "/api/v1/rift/audit",
        headers={**headers, "Idempotency-Key": "audit-big-1"},
        json={"action": "client_started", "detail": {"blob": "y" * 5000}},
    )
    assert too_long_detail.status_code == 413, too_long_detail.text


def test_telemetry_rate_limit_per_user(client):
    player = _register_and_device_token(client, "rift-rate1@example.com")
    headers = player["headers"]
    for index in range(60):
        response = client.post(
            "/api/v1/rift/telemetry",
            headers={**headers, "Idempotency-Key": f"rate-{index}"},
            json={"event": "heartbeat", "payload": {"i": index}},
        )
        assert response.status_code == 200, (index, response.text)
    blocked = client.post(
        "/api/v1/rift/telemetry",
        headers={**headers, "Idempotency-Key": "rate-60"},
        json={"event": "heartbeat"},
    )
    assert blocked.status_code == 429, blocked.text
    assert blocked.json()["code"] == "RIFT_TELEMETRY_RATE_LIMIT"

    # 幂等重放命中已有记录时不占新额度，也不被限流误伤
    replay = client.post(
        "/api/v1/rift/telemetry",
        headers={**headers, "Idempotency-Key": "rate-0"},
        json={"event": "heartbeat"},
    )
    assert replay.status_code == 200, replay.text
    assert replay.json()["duplicate"] is True

    other = _register_and_device_token(client, "rift-rate2@example.com")
    independent = client.post(
        "/api/v1/rift/telemetry",
        headers={**other["headers"], "Idempotency-Key": "rate-other-0"},
        json={"event": "heartbeat"},
    )
    assert independent.status_code == 200, independent.text
    assert independent.json()["duplicate"] is False

    with sqlite3.connect(_db_path(client)) as connection:
        assert connection.execute(
            "SELECT COUNT(*) FROM rift_telemetry WHERE user_id=?", (player["user_id"],),
        ).fetchone()[0] == 60


def test_rift_endpoints_require_auth(client):
    for method, path, body, extra in (
        ("GET", "/api/v1/rift/rules", None, {}),
        ("GET", "/api/v1/rift/manifest", None, {}),
        ("POST", "/api/v1/rift/audit", {"action": "client_started"}, {"Idempotency-Key": "noauth-1"}),
        ("POST", "/api/v1/rift/telemetry", {"event": "heartbeat"}, {"Idempotency-Key": "noauth-2"}),
    ):
        response = client.request(method, path, json=body, headers=extra)
        assert response.status_code == 401, (path, response.text)
        assert response.json()["code"] == "RIFT_AUTH_REQUIRED"


# ---------------------------------------------------------------------------
# g. 后台安全：普通用户 403 / 管理员 RBAC / CAS 冲突 / 审计记录
# ---------------------------------------------------------------------------

def test_admin_security_rbac_cas_and_audit(client, auth_headers):
    # 匿名访问后台 -> 401
    anonymous = client.get("/api/v1/rift/admin/overview")
    assert anonymous.status_code == 401, anonymous.text
    assert anonymous.json()["code"] == "UNAUTHORIZED"

    player = _register_and_device_token(client, "rift-admin-target@example.com")
    user_headers = player["headers"]

    # 已登录的普通官网用户访问后台（读/写）-> 403
    for method, path, body in (
        ("GET", "/api/v1/rift/admin/overview", None),
        ("GET", "/api/v1/rift/admin/audit", None),
        ("PUT", "/api/v1/rift/admin/rules", {"expected_version": 1, "notice": "hack"}),
    ):
        denied = client.request(method, path, headers=user_headers, json=body)
        assert denied.status_code == 403, (path, denied.text)
        assert denied.json()["code"] == "RBAC_FORBIDDEN"

    overview = client.get("/api/v1/rift/admin/overview", headers=auth_headers)
    assert overview.status_code == 200, overview.text
    assert overview.json()["counts"]["users"] == 1
    assert overview.json()["key_id"] == _pubkey(client)[1]

    stale = client.put("/api/v1/rift/admin/rules", headers=auth_headers, json={
        "expected_version": 99, "notice": "过期版本",
    })
    assert stale.status_code == 409, stale.text
    assert stale.json()["code"] == "RIFT_RULES_VERSION_CONFLICT"
    assert client.get("/api/v1/rift/admin/overview", headers=auth_headers).json()["rules_version"] == 1

    updated = client.put("/api/v1/rift/admin/rules", headers=auth_headers, json={
        "expected_version": 1, "notice": "新公告", "allowed_tiers": ["scout", "raid"],
    })
    assert updated.status_code == 200, updated.text
    assert updated.json()["payload"]["rules_version"] == 2
    assert updated.json()["payload"]["notice"] == "新公告"
    assert updated.json()["payload"]["allowed_tiers"] == ["scout", "raid"]

    with sqlite3.connect(_db_path(client)) as connection:
        rows = connection.execute(
            "SELECT user_id, action, detail_json, idem_key FROM rift_audit WHERE action='rules_updated'"
        ).fetchall()
    assert len(rows) == 1
    assert rows[0][0] == "bearer"
    assert rows[0][1] == "rules_updated"
    detail = json.loads(rows[0][2])
    assert detail["expected_version"] == 1
    assert detail["rules_version"] == 2
    assert detail["changes"]["notice"] == "新公告"

    audit_list = client.get("/api/v1/rift/admin/audit?limit=50", headers=auth_headers)
    assert audit_list.status_code == 200, audit_list.text
    assert audit_list.headers.get("cache-control") == "no-store"
    assert any(item["action"] == "rules_updated" for item in audit_list.json()["items"])

    overview_after = client.get("/api/v1/rift/admin/overview", headers=auth_headers).json()
    assert overview_after["rules_version"] == 2
    assert overview_after["counts"]["audit"] >= 1
    assert any(item["action"] == "rules_updated" for item in overview_after["recent_audit"])

    # 角色矩阵：reviewer 可读不可写
    admin_key = client.app.state.test_admin_key
    from app.auth import admin_key_fingerprint, hash_password
    with sqlite3.connect(_db_path(client)) as connection:
        connection.execute(
            "INSERT INTO admin_users (id, username, password_hash, admin_role, created_at, "
            "key_hash, key_fingerprint, key_issued_at) VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            (
                "reviewer-rift", "reviewer", hash_password("reviewer-password"), "reviewer",
                "2026-11-22T00:00:00+08:00", hash_password(admin_key),
                admin_key_fingerprint(admin_key), "2026-11-22T00:00:00+08:00",
            ),
        )
        connection.commit()
    login = client.post("/api/admin/login", json={
        "username": "reviewer", "password": "reviewer-password",
    })
    assert login.status_code == 200, login.text
    verified = client.post(
        "/api/admin/login/key", json={"key": admin_key},
        headers={"X-Admin-CSRF": login.json()["csrf_token"]},
    )
    assert verified.status_code == 200, verified.text
    admin_csrf = verified.json()["csrf_token"]
    reviewer_read = client.get("/api/v1/rift/admin/overview")
    assert reviewer_read.status_code == 200, reviewer_read.text
    reviewer_write = client.put(
        "/api/v1/rift/admin/rules",
        headers={"X-Admin-CSRF": admin_csrf},
        json={"expected_version": 2, "notice": "reviewer-hack"},
    )
    assert reviewer_write.status_code == 403, reviewer_write.text
    assert reviewer_write.json()["code"] == "RBAC_FORBIDDEN"
    assert client.get("/api/v1/rift/admin/overview", headers=auth_headers).json()["rules_version"] == 2


def test_admin_rules_validation(client, auth_headers):
    invalid_payloads = [
        {"expected_version": 1, "allowed_maps": []},
        {"expected_version": 1, "allowed_maps": ["desert", "moon"]},
        {"expected_version": 1, "allowed_tiers": ["scout", "nightmare"]},
        {"expected_version": 1, "notice": "x" * 201},
    ]
    for payload in invalid_payloads:
        response = client.put("/api/v1/rift/admin/rules", headers=auth_headers, json=payload)
        assert response.status_code == 422, (payload, response.text)
    overview = client.get("/api/v1/rift/admin/overview", headers=auth_headers).json()
    assert overview["rules_version"] == 1
    assert overview["rules"]["payload"]["allowed_maps"] == ["desert", "spacebase"]


# ---------------------------------------------------------------------------
# h. DB 状态回读 / 唯一索引 / 密钥路径与 key_id 覆盖
# ---------------------------------------------------------------------------

def test_db_state_readback_unique_indexes_and_signing_key_path(client, monkeypatch):
    from app.rift_control import signing

    # 默认密钥路径落在服务端数据目录（测试里即临时 DB 所在目录）
    original_key_file = os.environ["RIFT_SIGNING_KEY_FILE"]
    monkeypatch.delenv("RIFT_SIGNING_KEY_FILE", raising=False)
    expected_default = Path(_db_path(client)).parent / "rift-ed25519.pem"
    assert signing.signing_key_path(client.app.state.settings) == expected_default
    override_path = Path(_db_path(client)).parent / "override.pem"
    monkeypatch.setenv("RIFT_SIGNING_KEY_FILE", str(override_path))
    assert signing.signing_key_path(client.app.state.settings) == override_path
    monkeypatch.setenv("RIFT_SIGNING_KEY_FILE", original_key_file)

    player = _register_and_device_token(client, "rift-state@example.com")
    response = client.get("/api/v1/rift/rules", headers=player["headers"])
    assert response.status_code == 200, response.text

    with sqlite3.connect(_db_path(client)) as connection:
        state = connection.execute(
            "SELECT id, rules_json, rules_version, manifest_json, manifest_version, updated_at, updated_by "
            "FROM rift_control_state"
        ).fetchall()
        assert len(state) == 1
        row = state[0]
        assert row[0] == "global"
        assert json.loads(row[1]) == {
            "kill_switch": False,
            "allowed_maps": ["desert", "spacebase"],
            "allowed_tiers": ["scout", "raid", "abyss"],
            "notice": "官网管控已连接",
            "anti_cheat": {"min_integrity_score": 60, "max_kills_per_min": 10},
        }
        assert row[2] == 1
        assert json.loads(row[3]) == {
            "game": "RiftStrike",
            "title": "裂隙行动",
            "platform": "windows-x64",
            "desktop_only": True,
            "client_version": "1.0.0",
            "channel": "desktop",
            "download_path": "/downloads/RiftStrikeUE5_1.0.0_x64-win64.zip",
            "rules_endpoint": "/api/v1/rift/rules",
            "manifest_endpoint": "/api/v1/rift/manifest",
        }
        assert row[4] == 1
        assert row[5]
        assert row[6] == "system"

        for table in ("rift_audit", "rift_telemetry"):
            unique_indexes = []
            for index in connection.execute(f"PRAGMA index_list({table})").fetchall():
                if int(index[2]) == 1:
                    columns = [
                        info[2]
                        for info in connection.execute(f"PRAGMA index_info({index[1]})").fetchall()
                    ]
                    unique_indexes.append(columns)
            assert ["user_id", "idem_key"] in unique_indexes, (table, unique_indexes)

    # key_id 可用环境变量覆盖，并与 /rules 签名信封一致
    public_key, default_key_id, _ = _pubkey(client)
    assert default_key_id == hashlib.sha256(
        base64.b64decode(client.get("/api/v1/rift/pubkey").json()["public_key_b64"])
    ).hexdigest()[:16]
    monkeypatch.setenv("RIFT_SIGNING_KEY_ID", "custom-rift-key-id")
    info = client.get("/api/v1/rift/pubkey").json()
    assert info["key_id"] == "custom-rift-key-id"
    rules = client.get("/api/v1/rift/rules", headers=player["headers"]).json()
    assert rules["key_id"] == "custom-rift-key-id"
    _verify_envelope(rules, public_key, "custom-rift-key-id")

