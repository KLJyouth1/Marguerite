from __future__ import annotations

import base64
from datetime import datetime, timezone
import json

import pytest
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from fastapi.testclient import TestClient


def b64(data: bytes) -> str:
    return base64.urlsafe_b64encode(data).decode("ascii").rstrip("=")


def unb64(value: str) -> bytes:
    return base64.urlsafe_b64decode(value + "=" * (-len(value) % 4))


def raw_private_key(client: TestClient) -> str:
    return client.app.state.settings.license_private_key


def invite_for(client: TestClient, auth_headers: dict[str, str], email: str, tier_id: str = "personal_commercial") -> str:
    application = client.post("/api/applications", json={"email": email, "reason": "授权激活测试"})
    assert application.status_code == 201
    reviewed = client.post(
        f"/api/admin/applications/{application.json()['id']}/review",
        headers=auth_headers,
        json={"status": "approved", "note": "通过", "tier_id": tier_id},
    )
    assert reviewed.status_code == 200, reviewed.text
    return reviewed.json()["invite_code"]


def decoded(token: str) -> tuple[dict, dict, str]:
    header, payload, signature = token.split(".")
    return json.loads(unb64(header)), json.loads(unb64(payload)), signature


def resign(token: str, private_key: str, header: dict, payload: dict) -> str:
    key = Ed25519PrivateKey.from_private_bytes(unb64(private_key))
    unsigned = f"{b64(json.dumps(header, sort_keys=True, separators=(',', ':')).encode())}.{b64(json.dumps(payload, sort_keys=True, separators=(',', ':')).encode())}"
    return f"{unsigned}.{b64(key.sign(unsigned.encode('ascii')))}"


@pytest.fixture
def signed_case(client: TestClient, auth_headers: dict[str, str]):
    from app.licensing import verify_entitlement

    invite = invite_for(client, auth_headers, "verify@example.invalid")
    activated = client.post("/api/license/activate", json={"email": "verify@example.invalid", "invite_code": invite})
    assert activated.status_code == 201, activated.text
    token = activated.json()["entitlement_token"]
    keys = {client.app.state.settings.license_key_id: client.app.state.settings.license_public_key}
    assert verify_entitlement(token, keys)["tier"] == "personal_commercial"
    header, payload, _ = decoded(token)
    return {"client": client, "token": token, "keys": keys, "header": header, "payload": payload}


def test_invite_activation_and_entitlement_refresh(client: TestClient, auth_headers: dict[str, str]):
    invite = invite_for(client, auth_headers, "activate@example.invalid")
    activated = client.post("/api/license/activate", json={"email": "activate@example.invalid", "invite_code": invite})
    assert activated.status_code == 201, activated.text
    body = activated.json()
    assert body["ok"] is True
    assert body["access_token"]
    assert body["entitlement"]["tier"] == "personal_commercial"
    assert body["entitlement"]["features"]
    assert body["entitlement"]["kid"] == "test-key-1"
    assert body["entitlement"]["nonce"]
    assert body["entitlement"]["exp"] - body["entitlement"]["issued_at"] == 14 * 24 * 3600
    header, payload, _ = decoded(body["entitlement_token"])
    assert header == {"alg": "EdDSA", "kid": "test-key-1", "typ": "JWT"}
    assert payload == body["entitlement"]

    refreshed = client.get("/api/license/entitlement", headers={"Authorization": f"Bearer {body['access_token']}"})
    assert refreshed.status_code == 200, refreshed.text
    assert refreshed.json()["entitlement"]["tier"] == "personal_commercial"
    assert refreshed.json()["entitlement"]["nonce"] != body["entitlement"]["nonce"]
    assert client.get("/api/license/entitlement").status_code == 401


def test_account_activation_uses_license_user_not_admin_role(client: TestClient, auth_headers: dict[str, str]):
    created = client.post("/api/admin/users", headers=auth_headers, json={
        "email": "account@example.invalid", "password": "account-password", "tier_id": "small_organization",
    })
    assert created.status_code == 201, created.text
    activated = client.post("/api/license/activate", json={"email": "account@example.invalid", "password": "account-password"})
    assert activated.status_code == 201, activated.text
    assert activated.json()["entitlement"]["tier"] == "small_organization"
    assert "admin_role" not in activated.json()["entitlement"]
    assert client.post("/api/license/activate", json={"email": "account@example.invalid", "password": "wrong"}).status_code == 401


def test_activation_rejects_invalid_invite(client: TestClient):
    response = client.post("/api/license/activate", json={"email": "nobody@example.invalid", "invite_code": "invalid-invite"})
    assert response.status_code == 404
    assert response.json()["code"] == "INVITE_NOT_FOUND"


def test_activation_rejects_duplicate_invite(client: TestClient, auth_headers: dict[str, str]):
    invite = invite_for(client, auth_headers, "duplicate@example.invalid")
    assert client.post("/api/license/activate", json={"email": "duplicate@example.invalid", "invite_code": invite}).status_code == 201
    response = client.post("/api/license/activate", json={"email": "duplicate@example.invalid", "invite_code": invite})
    assert response.status_code == 409
    assert response.json()["code"] == "INVITE_ALREADY_USED"


def test_activation_rejects_revoked_tier(client: TestClient, auth_headers: dict[str, str]):
    invite = invite_for(client, auth_headers, "revoked-tier@example.invalid")
    assert client.post("/api/admin/license-tiers/personal_commercial/revoke", headers=auth_headers).status_code == 200
    response = client.post("/api/license/activate", json={"email": "revoked-tier@example.invalid", "invite_code": invite})
    assert response.status_code == 409
    assert response.json()["code"] == "LICENSE_TIER_REVOKED"


def test_entitlement_rejects_tampered_payload(signed_case):
    from app.licensing import LicenseTokenError, verify_entitlement

    tampered = dict(signed_case["payload"], tier="enterprise")
    token = signed_case["token"]
    tampered_token = f"{token.split('.')[0]}.{b64(json.dumps(tampered, sort_keys=True, separators=(',', ':')).encode())}.{token.split('.')[2]}"
    with pytest.raises(LicenseTokenError, match="TOKEN_SIGNATURE_INVALID"):
        verify_entitlement(tampered_token, signed_case["keys"])


def test_entitlement_rejects_unknown_kid(signed_case):
    from app.licensing import LicenseTokenError, verify_entitlement

    client = signed_case["client"]
    token = resign(
        signed_case["token"], raw_private_key(client),
        dict(signed_case["header"], kid="unknown-key"), dict(signed_case["payload"], kid="unknown-key"),
    )
    with pytest.raises(LicenseTokenError, match="TOKEN_KEY_UNKNOWN"):
        verify_entitlement(token, signed_case["keys"])


def test_entitlement_rejects_expired_token(signed_case):
    from app.licensing import LicenseTokenError, verify_entitlement

    expired = dict(signed_case["payload"], exp=int(datetime.now(timezone.utc).timestamp()) - 1)
    token = resign(signed_case["token"], raw_private_key(signed_case["client"]), signed_case["header"], expired)
    with pytest.raises(LicenseTokenError, match="TOKEN_EXPIRED"):
        verify_entitlement(token, signed_case["keys"])


def test_entitlement_rejects_forged_signature(signed_case):
    from app.licensing import LicenseTokenError, verify_entitlement

    forged = f"{signed_case['token'].rsplit('.', 1)[0]}.{b64(b'forged-signature' * 4)}"
    with pytest.raises(LicenseTokenError, match="TOKEN_SIGNATURE_INVALID"):
        verify_entitlement(forged, signed_case["keys"])


def test_admin_user_tier_change_and_revoke_are_audited(client: TestClient, auth_headers: dict[str, str]):
    created = client.post("/api/admin/users", headers=auth_headers, json={
        "email": "managed@example.invalid", "password": "managed-password", "tier_id": "personal_noncommercial",
    })
    assert created.status_code == 201, created.text
    user_id = created.json()["id"]
    changed = client.put(f"/api/admin/users/{user_id}/license", headers=auth_headers, json={"tier_id": "enterprise"})
    assert changed.status_code == 200, changed.text
    assert changed.json()["tier_id"] == "enterprise"
    revoked = client.post(f"/api/admin/users/{user_id}/license/revoke", headers=auth_headers)
    assert revoked.status_code == 200
    denied = client.post("/api/license/activate", json={"email": "managed@example.invalid", "password": "managed-password"})
    assert denied.status_code == 409
    assert denied.json()["code"] == "LICENSE_REVOKED"
    audit = client.get("/api/admin/audit", headers=auth_headers).json()
    assert any(item["action"] == "license.tier_change" and item["target"] == user_id for item in audit)
    users = client.get("/api/admin/users", headers=auth_headers).json()
    assert next(item for item in users if item["id"] == user_id)["license_status"] == "revoked"
