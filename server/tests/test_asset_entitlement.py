from __future__ import annotations

from datetime import datetime, timezone
import hashlib
import sqlite3

from fastapi.testclient import TestClient

from app.db import sqlite_path
from tests.test_api import bundle_bytes, upload
from tests.test_license import decoded, resign


def make_asset(client: TestClient, auth_headers: dict[str, str], visibility: str = "private", asset_id: str = "private-asset") -> bytes:
    payload = bundle_bytes(f'{{"asset":"{asset_id}"}}')
    created = upload(client, payload, asset_id=asset_id)
    assert created.status_code == 201, created.text
    assert created.json()["visibility"] == "public"
    assert client.post(f"/api/admin/assets/{asset_id}/review", headers=auth_headers, json={"status": "approved", "note": "已校验"}).status_code == 200
    changed = client.put(f"/api/admin/assets/{asset_id}/visibility", headers=auth_headers, json={"visibility": visibility})
    assert changed.status_code == 200, changed.text
    assert changed.json()["visibility"] == visibility
    return payload


def make_entitlement(client: TestClient, auth_headers: dict[str, str], tier_id: str = "personal_commercial", email: str = "asset@example.invalid") -> tuple[str, str]:
    created = client.post("/api/admin/users", headers=auth_headers, json={"email": email, "password": "asset-password", "tier_id": tier_id})
    assert created.status_code == 201, created.text
    activated = client.post("/api/license/activate", json={"email": email, "password": "asset-password"})
    assert activated.status_code == 201, activated.text
    return activated.json()["entitlement_token"], created.json()["id"]


def auth(token: str) -> dict[str, str]:
    return {"Authorization": f"Bearer {token}"}


def test_private_detail_without_credential_is_rejected(client: TestClient, auth_headers: dict[str, str]):
    make_asset(client, auth_headers)
    response = client.get("/api/assets/private-asset")
    assert response.status_code == 401
    assert response.json()["code"] == "ASSET_ENTITLEMENT_REQUIRED"


def test_private_download_without_credential_is_rejected(client: TestClient, auth_headers: dict[str, str]):
    make_asset(client, auth_headers)
    response = client.get("/api/assets/private-asset/download")
    assert response.status_code == 401
    assert response.json()["code"] == "ASSET_ENTITLEMENT_REQUIRED"


def test_credential_without_required_feature_is_rejected(client: TestClient, auth_headers: dict[str, str]):
    make_asset(client, auth_headers)
    token, _ = make_entitlement(client, auth_headers, tier_id="personal_noncommercial")
    detail = client.get("/api/assets/private-asset", headers=auth(token))
    download = client.get("/api/assets/private-asset/download", headers=auth(token))
    assert detail.status_code == 403
    assert detail.json()["code"] == "TIER_ASSET_VISIBILITY"
    assert download.status_code == 403
    assert download.json()["code"] == "TIER_ASSET_VISIBILITY"


def test_expired_credential_is_rejected(client: TestClient, auth_headers: dict[str, str]):
    make_asset(client, auth_headers)
    token, _ = make_entitlement(client, auth_headers)
    header, payload, _ = decoded(token)
    expired = dict(payload, exp=int(datetime.now(timezone.utc).timestamp()) - 1)
    expired_token = resign(token, client.app.state.settings.license_private_key, header, expired)
    detail = client.get("/api/assets/private-asset", headers=auth(expired_token))
    download = client.get("/api/assets/private-asset/download", headers=auth(expired_token))
    assert detail.status_code == 401
    assert detail.json()["code"] == "TOKEN_EXPIRED"
    assert download.status_code == 401
    assert download.json()["code"] == "TOKEN_EXPIRED"


def test_revoked_credential_is_rejected(client: TestClient, auth_headers: dict[str, str]):
    make_asset(client, auth_headers)
    token, user_id = make_entitlement(client, auth_headers)
    assert client.post(f"/api/admin/users/{user_id}/license/revoke", headers=auth_headers).status_code == 200
    detail = client.get("/api/assets/private-asset", headers=auth(token))
    download = client.get("/api/assets/private-asset/download", headers=auth(token))
    assert detail.status_code == 409
    assert detail.json()["code"] == "LICENSE_REVOKED"
    assert download.status_code == 409
    assert download.json()["code"] == "LICENSE_REVOKED"


def test_valid_credential_downloads_exact_bytes(client: TestClient, auth_headers: dict[str, str]):
    expected = make_asset(client, auth_headers)
    token, _ = make_entitlement(client, auth_headers)
    detail = client.get("/api/assets/private-asset", headers=auth(token))
    downloaded = client.get("/api/assets/private-asset/download", headers=auth(token))
    assert detail.status_code == 200
    assert detail.json()["visibility"] == "private"
    assert downloaded.status_code == 200
    assert downloaded.content == expected


def test_list_and_organization_visibility_use_the_same_entitlement_rules(client: TestClient, auth_headers: dict[str, str]):
    make_asset(client, auth_headers, visibility="public", asset_id="public-asset")
    make_asset(client, auth_headers, visibility="private", asset_id="private-asset")
    make_asset(client, auth_headers, visibility="organization", asset_id="organization-asset")
    public = client.get("/api/assets")
    assert public.status_code == 200
    assert [item["id"] for item in public.json()] == ["public-asset"]

    private_token, _ = make_entitlement(client, auth_headers, email="private-list@example.invalid")
    private = client.get("/api/assets", headers=auth(private_token))
    assert {item["id"] for item in private.json()} == {"public-asset", "private-asset"}
    assert client.get("/api/assets/organization-asset", headers=auth(private_token)).status_code == 403

    organization_token, _ = make_entitlement(client, auth_headers, tier_id="small_organization", email="org-list@example.invalid")
    organization = client.get("/api/assets", headers=auth(organization_token))
    assert {item["id"] for item in organization.json()} == {"public-asset", "private-asset", "organization-asset"}
    assert client.get("/api/assets/organization-asset", headers=auth(organization_token)).status_code == 200


def test_feature_key_mapping_is_stable_and_signed(client: TestClient, auth_headers: dict[str, str]):
    expected = {
        "personal_noncommercial": ["workbench.chat"],
        "personal_commercial": [
            "workbench.chat", "workbench.tools.shell", "workbench.export.pdf",
            "market.private.read", "market.private.download",
        ],
        "professional": [
            "workbench.chat", "workbench.tools.shell", "workbench.export.pdf",
            "workbench.tools.browser", "workbench.models.premium", "workbench.agents.multi",
            "market.private.read", "market.private.download",
        ],
        "small_organization": [
            "workbench.chat", "workbench.tools.shell", "workbench.export.pdf",
            "workbench.tools.browser", "workbench.models.premium", "workbench.agents.multi",
            "market.private.read", "market.private.download", "organization.workspace",
        ],
        "enterprise": [
            "workbench.chat", "workbench.tools.shell", "workbench.export.pdf",
            "workbench.tools.browser", "workbench.models.premium", "workbench.agents.multi",
            "market.private.read", "market.private.download", "organization.workspace",
        ],
    }
    tiers = client.get("/api/license-tiers")
    assert tiers.status_code == 200
    assert {item["id"]: item["feature_keys"] for item in tiers.json()} == expected
    # 保留键只登记，服务端语义固定「未启用」，不随档位签发。
    database = client.app.state.settings.database_url.removeprefix("sqlite:///")
    with sqlite3.connect(database) as connection:
        description = connection.execute(
            "SELECT description FROM mt_feature_catalog WHERE key='support.commercial'"
        ).fetchone()[0]
    assert "只登记" in description and "不对外售卖" in description
    token, _ = make_entitlement(client, auth_headers)
    _, payload, _ = decoded(token)
    assert payload["features"] == expected["personal_commercial"]
    assert all(key.isascii() and key == key.lower() for key in payload["features"])


def access_audit(client: TestClient, action: str, asset_id: str) -> list[sqlite3.Row]:
    with sqlite3.connect(sqlite_path(client.app.state.settings.database_url)) as connection:
        connection.row_factory = sqlite3.Row
        return connection.execute(
            "SELECT * FROM asset_access_audit WHERE action=? AND asset_id=? ORDER BY id",
            (action, asset_id),
        ).fetchall()


def test_private_visibility_list_without_credential_is_rejected_and_audited(client: TestClient, auth_headers: dict[str, str]):
    make_asset(client, auth_headers)
    response = client.get(
        "/api/assets",
        params={"visibility": "private"},
        headers={"X-Marguerite-Device": "anonymous-proof-device"},
    )
    assert response.status_code == 401
    assert response.json()["code"] == "ASSET_ENTITLEMENT_REQUIRED"
    rows = access_audit(client, "list", "private")
    assert len(rows) == 1
    assert rows[0]["subject"] == "anonymous"
    assert rows[0]["entitlement_nonce_hash"] == ""
    assert rows[0]["result"] == "ASSET_ENTITLEMENT_REQUIRED"
    assert len(rows[0]["device_hash"]) == 64
    assert rows[0]["at"]


def test_read_only_entitlement_lists_and_reads_but_cannot_download(client: TestClient, auth_headers: dict[str, str]):
    expected = make_asset(client, auth_headers)
    token, user_id = make_entitlement(client, auth_headers)
    header, payload, _ = decoded(token)
    read_only = resign(
        token,
        client.app.state.settings.license_private_key,
        header,
        dict(payload, features=["market.private.read"]),
    )
    headers = dict(auth(read_only), **{"X-Marguerite-Device": "read-only-proof-device"})
    listed = client.get("/api/assets", params={"visibility": "private"}, headers=headers)
    detail = client.get("/api/assets/private-asset", headers=headers)
    downloaded = client.get("/api/assets/private-asset/download", headers=headers)
    assert listed.status_code == 200
    assert [item["id"] for item in listed.json()] == ["private-asset"]
    assert detail.status_code == 200
    assert downloaded.status_code == 403
    assert downloaded.json()["code"] == "ASSET_FEATURE_REQUIRED"
    assert downloaded.content != expected

    nonce_hash = hashlib.sha256(payload["nonce"].encode("utf-8")).hexdigest()
    for action, asset_id, result in (
        ("list", "private", "allowed"),
        ("read", "private-asset", "allowed"),
        ("download", "private-asset", "ASSET_FEATURE_REQUIRED"),
    ):
        rows = access_audit(client, action, asset_id)
        assert len(rows) == 1
        assert rows[0]["subject"] == user_id
        assert rows[0]["entitlement_nonce_hash"] == nonce_hash
        assert rows[0]["result"] == result
        assert len(rows[0]["device_hash"]) == 64


def test_full_entitlement_and_public_asset_access_are_audited_separately(client: TestClient, auth_headers: dict[str, str]):
    private_bytes = make_asset(client, auth_headers)
    public_bytes = make_asset(client, auth_headers, visibility="public", asset_id="public-asset")
    token, user_id = make_entitlement(client, auth_headers)
    headers = dict(auth(token), **{"X-Marguerite-Device": "full-proof-device"})
    listed = client.get("/api/assets", params={"visibility": "private"}, headers=headers)
    downloaded = client.get("/api/assets/private-asset/download", headers=headers)
    public_detail = client.get("/api/assets/public-asset")
    public_download = client.get("/api/assets/public-asset/download")
    assert listed.status_code == 200
    assert [item["id"] for item in listed.json()] == ["private-asset"]
    assert downloaded.status_code == 200
    assert downloaded.content == private_bytes
    assert public_detail.status_code == 200
    assert public_download.status_code == 200
    assert public_download.content == public_bytes

    _, payload, _ = decoded(token)
    nonce_hash = hashlib.sha256(payload["nonce"].encode("utf-8")).hexdigest()
    allowed = access_audit(client, "download", "private-asset")
    assert len(allowed) == 1
    assert allowed[0]["subject"] == user_id
    assert allowed[0]["entitlement_nonce_hash"] == nonce_hash
    assert allowed[0]["result"] == "allowed"
    assert access_audit(client, "download", "public-asset") == []


def test_download_only_entitlement_does_not_imply_private_read(client: TestClient, auth_headers: dict[str, str]):
    make_asset(client, auth_headers)
    token, _ = make_entitlement(client, auth_headers)
    header, payload, _ = decoded(token)
    download_only = resign(
        token,
        client.app.state.settings.license_private_key,
        header,
        dict(payload, features=["market.private.download"]),
    )
    headers = auth(download_only)
    listed = client.get("/api/assets", params={"visibility": "private"}, headers=headers)
    detail = client.get("/api/assets/private-asset", headers=headers)
    downloaded = client.get("/api/assets/private-asset/download", headers=headers)
    assert listed.status_code == 403
    assert detail.status_code == 403
    assert downloaded.status_code == 403
    assert downloaded.json()["code"] == "ASSET_FEATURE_REQUIRED"
    assert "market.private.read" in downloaded.json()["error"]
    rows = access_audit(client, "download", "private-asset")
    assert len(rows) == 1
    assert rows[0]["result"] == "ASSET_FEATURE_REQUIRED"
