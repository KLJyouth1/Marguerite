from __future__ import annotations

import hashlib
import io
import json
import sqlite3
import zipfile

from fastapi.testclient import TestClient


def bundle_bytes(text: str = '{"name":"offline-ok"}', entry: str = "manifest.json") -> bytes:
    output = io.BytesIO()
    with zipfile.ZipFile(output, "w", zipfile.ZIP_DEFLATED) as archive:
        archive.writestr(entry, text)
    return output.getvalue()


def metadata(asset_id: str = "offline-test") -> str:
    return json.dumps({
        "id": asset_id,
        "kind": "case",
        "license": "MIT",
        "min_kernel": "0.2.20",
        "name": "离线测试资产",
        "version": "1.0.0",
        "description": "测试用",
    }, ensure_ascii=False)


def upload(client: TestClient, payload: bytes | None = None, asset_id: str = "offline-test", filename: str = "offline.marguerite-bundle"):
    return client.post(
        "/api/admin/assets",
        headers={"Authorization": "Bearer test-admin-token"},
        data={"metadata": metadata(asset_id)},
        files={"file": (filename, payload or bundle_bytes(), "application/zip")},
    )


def test_health_license_and_empty_assets(client: TestClient):
    health = client.get("/api/health")
    assert health.status_code == 200
    assert health.json()["status"] == "ok"
    assert health.json()["db"] == "ok"
    assert health.json()["version"]
    assert health.json()["time"].endswith("+08:00")

    tiers = client.get("/api/license-tiers")
    assert tiers.status_code == 200
    assert len(tiers.json()) == 4
    assert [tier["name"] for tier in tiers.json()] == ["个人非商用", "个人商用", "小型组织（≤20 人，含）", "企业（>20 人）"]
    assert tiers.json()[2]["max_members"] == 20
    assert tiers.json()[3]["min_members"] == 21
    assert all("note" in tier and "features" in tier for tier in tiers.json())

    assets = client.get("/api/assets")
    assert assets.status_code == 200
    assert assets.json() == []


def test_campaigns_are_filtered_before_serialization(client: TestClient):
    active = client.get("/api/campaigns", params={
        "at": "2026-11-15T12:00:00+08:00",
        "page": "/index.html",
        "scope": "all",
    })
    assert active.status_code == 200
    assert len(active.json()) == 1
    assert active.json()[0]["note"] == "示例，待所有者确认"

    expired = client.get("/api/campaigns", params={
        "at": "2027-01-01T00:00:00+08:00",
        "page": "/index.html",
        "scope": "all",
    })
    assert expired.status_code == 200
    assert expired.json() == []
    wrong_page = client.get("/api/campaigns", params={
        "at": "2026-11-15T12:00:00+08:00",
        "page": "/other.html",
        "scope": "all",
    })
    assert wrong_page.json() == []


def test_admin_endpoints_require_bearer(client: TestClient):
    assert client.get("/api/admin/campaigns").status_code == 401
    assert client.get("/api/stats/summary").status_code == 401
    response = client.post("/api/admin/campaigns", json={})
    assert response.status_code == 401
    assert response.json()["code"] == "UNAUTHORIZED"


def test_campaign_validation_matches_site_rules(client: TestClient, auth_headers: dict[str, str]):
    valid = {
        "id": "campaign-test",
        "title": "测试活动",
        "start": "2026-11-01T00:00:00+08:00",
        "end": "2026-12-01T00:00:00+08:00",
        "page": "/index.html",
        "scope": "individual",
        "note": "测试用",
    }
    reversed_window = dict(valid, end="2026-10-01T00:00:00+08:00")
    response = client.post("/api/admin/campaigns", headers=auth_headers, json=reversed_window)
    assert response.status_code == 422
    assert response.json()["code"] == "VALIDATION_ERROR"

    assert client.post("/api/admin/campaigns", headers=auth_headers, json=dict(valid, start="2026-11-01T00:00:00Z")).status_code == 422
    assert client.post("/api/admin/campaigns", headers=auth_headers, json=dict(valid, scope="user")).status_code == 422
    assert client.post("/api/admin/campaigns", headers=auth_headers, json=dict(valid, page="/missing.html")).status_code == 422

    created = client.post("/api/admin/campaigns", headers=auth_headers, json=valid)
    assert created.status_code == 201
    listed = client.get("/api/admin/campaigns", headers=auth_headers)
    assert listed.status_code == 200
    assert any(item["id"] == "campaign-test" for item in listed.json())


def test_upload_download_and_real_stats(client: TestClient, auth_headers: dict[str, str]):
    payload = bundle_bytes()
    created = upload(client, payload)
    assert created.status_code == 201, created.text
    body = created.json()
    assert body["sha256"] == hashlib.sha256(payload).hexdigest()
    assert body["size"] == len(payload)

    reviewed = client.post("/api/admin/assets/offline-test/review", headers=auth_headers, json={"status": "approved", "note": "已校验"})
    assert reviewed.status_code == 200
    listed = client.get("/api/assets", params={"kind": "case", "license": "MIT", "min_kernel": "0.2.20"})
    assert listed.status_code == 200
    assert [item["id"] for item in listed.json()] == ["offline-test"]
    assert client.get("/api/assets", params={"kind": "other"}).json() == []

    detail = client.get("/api/assets/offline-test")
    assert detail.status_code == 200
    assert detail.json()["download_url"] == "/api/assets/offline-test/download"
    downloaded = client.get("/api/assets/offline-test/download")
    assert downloaded.status_code == 200
    assert downloaded.content == payload
    assert downloaded.headers["x-content-sha256"] == hashlib.sha256(payload).hexdigest()
    assert "attachment" in downloaded.headers["content-disposition"]

    stats = client.get("/api/stats/summary", headers=auth_headers)
    assert stats.status_code == 200
    assert stats.json()["assets_total"] == 1
    assert stats.json()["downloads_total"] == 1
    assert stats.json()["source"] == "sqlite"
    assert upload(client, payload).status_code == 409


def test_upload_rejects_unsafe_or_invalid_bundles(client: TestClient):
    assert upload(client, bundle_bytes("<script>alert(1)</script>"), asset_id="script-test").status_code == 422
    assert upload(client, bundle_bytes("path=C:\\Windows\\system.ini"), asset_id="absolute-test").status_code == 422
    assert upload(client, bundle_bytes(entry="../escape.txt"), asset_id="traversal-test").status_code == 422
    assert upload(client, b"not-a-zip", asset_id="invalid-zip").status_code == 422
    assert upload(client, filename="offline.exe", asset_id="extension-test").status_code == 422
    assert upload(client, filename="../offline.zip", asset_id="filename-test").status_code == 422


def test_download_rejects_database_hash_mismatch(client: TestClient, tmp_path, auth_headers):
    assert upload(client).status_code == 201
    assert client.post("/api/admin/assets/offline-test/review", headers=auth_headers, json={"status": "approved", "note": "已校验"}).status_code == 200
    database = tmp_path / "data" / "site.db"
    with sqlite3.connect(database) as connection:
        connection.execute("UPDATE assets SET sha256 = ? WHERE id = 'offline-test'", ("0" * 64,))
    response = client.get("/api/assets/offline-test/download")
    assert response.status_code == 409
    assert response.json()["code"] == "ASSET_HASH_MISMATCH"


def test_health_returns_503_when_database_is_unavailable(tmp_path, monkeypatch):
    monkeypatch.setenv("DATABASE_URL", f"sqlite:///{(tmp_path / 'missing' / 'site.db').as_posix()}")
    monkeypatch.setenv("UPLOAD_DIR", str(tmp_path / "uploads"))
    monkeypatch.setenv("PAGE_WHITELIST_FILE", str(tmp_path / "pages.json"))
    monkeypatch.setenv("ADMIN_TOKEN", "test-admin-token")
    from app.main import create_app

    with TestClient(create_app()) as unavailable:
        response = unavailable.get("/api/health")
    assert response.status_code == 503
    assert response.json()["db"] == "unavailable"
