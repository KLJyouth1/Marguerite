from __future__ import annotations

import base64
import json
from pathlib import Path
import sqlite3
import sys
import zlib

import pytest
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding, NoEncryption, PrivateFormat, PublicFormat
from fastapi.testclient import TestClient

SERVER = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(SERVER))

from app.auth import admin_key_fingerprint, hash_password  # noqa: E402
from scripts.migrate import migrate  # noqa: E402

PASSWORD = "correct horse battery"
TEST_ADMIN_KEY = "K" * 168


@pytest.fixture()
def db(tmp_path: Path):
    from app.multitenant.db import Database

    path = tmp_path / "mt.db"
    database = Database(f"sqlite:///{path.as_posix()}", busy_timeout_ms=30_000)
    database.migrate()
    # 注册要写协议同意证据，DB 级夹具也必须先建 eco_* 表与协议种子。
    import sqlite3

    from app.ecosystem.db import migrate_ecosystem

    with sqlite3.connect(path) as connection:
        migrate_ecosystem(connection)
    yield database
    database.close()


@pytest.fixture()
def mt_client(tmp_path: Path, monkeypatch: pytest.MonkeyPatch):
    database = tmp_path / "data" / "site.db"
    pages = tmp_path / "pages.json"
    pages.write_text(json.dumps(["/index.html", "/index.en.html"]), encoding="utf-8")
    monkeypatch.setenv("DATABASE_URL", f"sqlite:///{database.as_posix()}")
    monkeypatch.setenv("UPLOAD_DIR", str(tmp_path / "uploads"))
    monkeypatch.setenv("PAGE_WHITELIST_FILE", str(pages))
    monkeypatch.setenv("ADMIN_TOKEN", "test-admin-token")
    # 固定测试用户名/邮箱绑定，避免继承宿主 .env 的 ADMIN_USERNAME/ADMIN_EMAIL。
    monkeypatch.setenv("ADMIN_USERNAME", "owner")
    monkeypatch.setenv("ADMIN_EMAIL", "")
    monkeypatch.setenv("ADMIN_PASSWORD_HASH", hash_password("test-password"))
    monkeypatch.setenv("SESSION_SECRET", "test-session-secret")
    monkeypatch.setenv("COOKIE_SECURE", "auto")
    monkeypatch.setenv("PRIVACY_SALT", "test-privacy-salt")
    monkeypatch.setenv("MT_MAIL_MODE", "sandbox")
    monkeypatch.setenv("MARGUERITE_MULTITENANT_ENABLED", "true")
    monkeypatch.setenv("SANDBOX_PAYMENT_SECRET", "test-sandbox-secret")
    private_key = Ed25519PrivateKey.generate()
    private_raw = private_key.private_bytes(Encoding.Raw, PrivateFormat.Raw, NoEncryption())
    public_raw = private_key.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)
    monkeypatch.setenv("LICENSE_PRIVATE_KEY", base64.urlsafe_b64encode(private_raw).decode("ascii").rstrip("="))
    monkeypatch.setenv("LICENSE_PUBLIC_KEY", base64.urlsafe_b64encode(public_raw).decode("ascii").rstrip("="))
    monkeypatch.setenv("LICENSE_KEY_ID", "test-key-1")
    monkeypatch.setenv("SITE_ENV_FILE", str(tmp_path / ".env"))
    monkeypatch.setenv("CAMPAIGNS_JSON_FILE", str(tmp_path / "data" / "campaigns.json"))
    monkeypatch.setenv("LICENSE_TIERS_JSON_FILE", str(tmp_path / "data" / "license-tiers.json"))
    monkeypatch.setenv("SITE_BASE_URL", "")
    migrate(f"sqlite:///{database.as_posix()}", SERVER / "db" / "schema.sql", SERVER / "db" / "seed.sql")
    from app.main import create_app

    with TestClient(create_app(), base_url="http://127.0.0.1") as client:
        with sqlite3.connect(database) as connection:
            connection.execute(
                "UPDATE admin_users SET key_hash=?, key_fingerprint=?, key_issued_at=? WHERE username='owner'",
                (hash_password(TEST_ADMIN_KEY), admin_key_fingerprint(TEST_ADMIN_KEY), "2026-11-22T00:00:00+08:00"),
            )
            connection.commit()
        client.app.state.test_admin_key = TEST_ADMIN_KEY
        yield client


def register(db, email: str = "owner@example.invalid", org_name: str = "Org", at_ms: int | None = None):
    from app.ecosystem.service import current_agreements
    from app.multitenant.auth import AuthService

    with db.connection() as connection:
        agreements = [
            {"code": item["code"], "version": item["version"]}
            for item in current_agreements(connection, "register")
        ]
    # 注册限流按 IP 计（5 次/小时，产品契约见 test_register_is_rate_limited_per_ip）。
    # 夹具模拟的是互不相同的真实用户（如 ERP 六角色各建独立租户），不能共用一个
    # 来源 IP，否则第 6 个用户起被 429 误伤。按邮箱派生确定性 IP：同邮箱同 IP，
    # 跨邮箱互不占用限流窗口。
    crc = zlib.crc32(email.encode("utf-8")) & 0xFFFFFF
    client_ip = f"10.{(crc >> 16) & 0xFF}.{(crc >> 8) & 0xFF}.{crc & 0xFF}"
    return AuthService(db, privacy_salt="test-privacy-salt", mail_mode="sandbox").register(
        email=email,
        password=PASSWORD,
        org_name=org_name,
        device_name="pytest",
        client_ip=client_ip,
        base_url="http://127.0.0.1",
        agreements=agreements,
        at_ms=at_ms,
    )
