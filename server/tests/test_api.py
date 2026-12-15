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


def test_site_links_are_relative_and_available_without_auth(client: TestClient):
    links = client.get("/api/site/links")
    assert links.status_code == 200
    assert links.json()["account_console"] == "/account/"
    assert links.json()["admin_console"] == "/admin/"
    assert links.json()["health"] == "/api/health"
    assert links.json()["version"]


def test_health_license_and_empty_assets(client: TestClient):
    health = client.get("/api/health")
    assert health.status_code == 200
    assert health.json()["status"] == "ok"
    assert health.json()["db"] == "ok"
    assert health.json()["version"]
    assert health.json()["time"].endswith("+08:00")

    tiers = client.get("/api/license-tiers")
    assert tiers.status_code == 200
    assert len(tiers.json()) == 5
    assert [tier["name"] for tier in tiers.json()] == ["个人非商用", "个人商用", "专业", "小型组织（≤20 人，含）", "企业（>20 人）"]
    assert tiers.json()[3]["max_members"] == 20
    assert tiers.json()[4]["min_members"] == 21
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


def test_pages_whitelist_rebuilt_from_live_site(client: TestClient, auth_headers: dict[str, str],
                                                monkeypatch):
    from pathlib import Path

    server = Path(__file__).resolve().parents[1]
    config = server / "config" / "pages.json"
    whitelist = json.loads(config.read_text(encoding="utf-8"))
    site = server.parent / "website"
    live = {"/" + item.name for item in site.glob("*.html")}
    # BCA 子页（项目页 + 每条列表各自成页）同样属于活动页，纳入白名单对账。
    live |= {"/" + item.relative_to(site).as_posix() for item in (site / "bca").rglob("*.html")}
    live.discard("/index.en.html")  # 已退役的重定向壳，不再是活动页
    assert set(whitelist) == live
    assert "/index.en.html" not in whitelist

    # 切到仓库里的真实白名单，验证退役页与不存在的页都会被 422 拒绝。
    monkeypatch.setattr(client.app.state.settings, "page_whitelist_file", config)
    valid = {
        "id": "campaign-whitelist",
        "title": "白名单用例",
        "start": "2026-11-01T00:00:00+08:00",
        "end": "2026-12-01T00:00:00+08:00",
        "page": "/pro.html",
        "scope": "individual",
        "note": "白名单用例",
    }
    retired = client.post("/api/admin/campaigns", headers=auth_headers,
                          json=dict(valid, id="campaign-retired", page="/index.en.html"))
    assert retired.status_code == 422
    assert retired.json()["code"] == "VALIDATION_ERROR"
    outside = client.post("/api/admin/campaigns", headers=auth_headers,
                          json=dict(valid, id="campaign-outside", page="/not-a-page.html"))
    assert outside.status_code == 422
    accepted = client.post("/api/admin/campaigns", headers=auth_headers, json=valid)
    assert accepted.status_code == 201, accepted.text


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


def test_health_returns_503_when_required_tables_missing_without_auto_migrate(client, monkeypatch):
    database = client.app.state.settings.database_url.removeprefix("sqlite:///")
    with sqlite3.connect(database) as connection:
        connection.execute("PRAGMA foreign_keys=OFF")
        connection.execute("DROP TABLE mt_sessions")
        connection.commit()
    monkeypatch.setenv("MARGUERITE_AUTO_MIGRATE", "false")
    from app.main import create_app

    with TestClient(create_app()) as incomplete:
        response = incomplete.get("/api/health")
    assert response.status_code == 503, response.text
    body = response.json()
    assert body["db"] == "schema_incomplete"
    assert "mt_sessions" in body["missing_tables"]


def test_health_postgres_does_not_require_unsupported_site_tables(monkeypatch):
    from app import main as main_module

    class FakeConnection:
        dialect = "postgres"

        def execute(self, sql, params=()):
            class Result:
                def fetchone(self):
                    return (1,)
            return Result()

        def close(self):
            return None

    present = {
        "mt_users", "mt_orgs", "mt_memberships", "mt_sessions",
        "mt_orders", "mt_entitlements", "gw_channels", "gw_schema_migrations",
    }
    monkeypatch.setattr(main_module, "_run_startup_migrations", lambda settings, db: None)
    monkeypatch.setattr(main_module, "ensure_owner", lambda settings: None)
    monkeypatch.setattr(main_module, "connect", lambda url: FakeConnection())
    monkeypatch.setattr(main_module, "table_names", lambda connection: present)
    monkeypatch.setenv("DATABASE_URL", "postgresql://user:pass@example.invalid/marguerite")
    monkeypatch.setenv("ADMIN_TOKEN", "test-admin-token")
    app = main_module.create_app()
    health_route = next(route for route in app.routes if getattr(route, "path", "") == "/api/health")
    response = health_route.endpoint()
    assert response["status"] == "ok"
    assert response["db"] == "ok"

    present.remove("mt_sessions")
    missing_response = health_route.endpoint()
    assert missing_response.status_code == 503
    assert "mt_sessions" in missing_response.body.decode("utf-8")


def test_health_returns_503_when_database_is_unavailable(tmp_path, monkeypatch):
    """显式关闭自动迁移时，库不存在必须如实 503，而不是被悄悄建成空库。

    默认 ``MARGUERITE_AUTO_MIGRATE=true`` 会为新库自动建表（见
    ``tests/test_site_migrate.py``）；本用例只覆盖运维选择自行管理库结构
    （``MARGUERITE_AUTO_MIGRATE=false``）时「数据库不可用 → 503」的分支，
    防止健康检查把「连不上库」伪装成「服务正常」。
    """
    monkeypatch.setenv("MARGUERITE_AUTO_MIGRATE", "false")
    monkeypatch.setenv("DATABASE_URL", f"sqlite:///{(tmp_path / 'missing' / 'site.db').as_posix()}")
    monkeypatch.setenv("UPLOAD_DIR", str(tmp_path / "uploads"))
    monkeypatch.setenv("PAGE_WHITELIST_FILE", str(tmp_path / "pages.json"))
    monkeypatch.setenv("ADMIN_TOKEN", "test-admin-token")
    from app.main import create_app

    with TestClient(create_app()) as unavailable:
        response = unavailable.get("/api/health")
    assert response.status_code == 503
    assert response.json()["db"] == "unavailable"
