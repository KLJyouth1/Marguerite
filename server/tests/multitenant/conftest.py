from __future__ import annotations

import base64
import json
from pathlib import Path
import sys

import pytest
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding, NoEncryption, PrivateFormat, PublicFormat
from fastapi.testclient import TestClient

SERVER = Path(__file__).resolve().parents[2]
sys.path.insert(0, str(SERVER))

from app.auth import hash_password  # noqa: E402
from scripts.migrate import migrate  # noqa: E402

PASSWORD = "correct horse battery"


@pytest.fixture()
def db(tmp_path: Path):
    from app.multitenant.db import Database

    database = Database(f"sqlite:///{(tmp_path / 'mt.db').as_posix()}", busy_timeout_ms=30_000)
    database.migrate()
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
        yield client


def register(db, email: str = "owner@example.invalid", org_name: str = "Org"):
    from app.multitenant.auth import AuthService

    return AuthService(db, privacy_salt="test-privacy-salt", mail_mode="sandbox").register(
        email=email,
        password=PASSWORD,
        org_name=org_name,
        device_name="pytest",
        client_ip="127.0.0.1",
        base_url="http://127.0.0.1",
    )
