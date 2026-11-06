from __future__ import annotations

import base64
import json
from pathlib import Path
import sys

import pytest
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding, NoEncryption, PrivateFormat, PublicFormat
from fastapi.testclient import TestClient

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from scripts.migrate import migrate  # noqa: E402
from app.auth import hash_password  # noqa: E402


@pytest.fixture
def client(tmp_path: Path, monkeypatch: pytest.MonkeyPatch):
    database = tmp_path / "data" / "site.db"
    pages = tmp_path / "pages.json"
    pages.write_text(json.dumps(["/index.html", "/index.en.html"]), encoding="utf-8")
    monkeypatch.setenv("DATABASE_URL", f"sqlite:///{database.as_posix()}")
    monkeypatch.setenv("UPLOAD_DIR", str(tmp_path / "uploads"))
    monkeypatch.setenv("PAGE_WHITELIST_FILE", str(pages))
    monkeypatch.setenv("ADMIN_TOKEN", "test-admin-token")
    monkeypatch.setenv("ADMIN_PASSWORD_HASH", hash_password("test-password"))
    monkeypatch.setenv("SESSION_SECRET", "test-session-secret")
    monkeypatch.setenv("COOKIE_SECURE", "false")
    monkeypatch.setenv("PRIVACY_SALT", "test-privacy-salt")
    private_key = Ed25519PrivateKey.generate()
    private_raw = private_key.private_bytes(Encoding.Raw, PrivateFormat.Raw, NoEncryption())
    public_raw = private_key.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)
    monkeypatch.setenv("LICENSE_PRIVATE_KEY", base64.urlsafe_b64encode(private_raw).decode("ascii").rstrip("="))
    monkeypatch.setenv("LICENSE_PUBLIC_KEY", base64.urlsafe_b64encode(public_raw).decode("ascii").rstrip("="))
    monkeypatch.setenv("LICENSE_KEY_ID", "test-key-1")
    monkeypatch.setenv("SITE_ENV_FILE", str(tmp_path / ".env"))
    monkeypatch.setenv("CAMPAIGNS_JSON_FILE", str(tmp_path / "data" / "campaigns.json"))
    monkeypatch.setenv("LICENSE_TIERS_JSON_FILE", str(tmp_path / "data" / "license-tiers.json"))
    monkeypatch.setenv("SITE_BASE_URL", "https://example.invalid")
    for key in ("SMTP_HOST", "SMTP_PORT", "SMTP_TLS", "SMTP_USERNAME", "SMTP_PASSWORD", "SMTP_FROM", "SMTP_REPLY_TO", "WECHAT_MCHID", "WECHAT_APPID", "WECHAT_APIV3_KEY", "WECHAT_CERT_PATH", "WECHAT_CERT_SERIAL", "WECHAT_NOTIFY_URL"):
        monkeypatch.delenv(key, raising=False)
    migrate(f"sqlite:///{database.as_posix()}", ROOT / "db" / "schema.sql", ROOT / "db" / "seed.sql")
    from app.main import create_app

    with TestClient(create_app()) as test_client:
        yield test_client


@pytest.fixture
def auth_headers() -> dict[str, str]:
    return {"Authorization": "Bearer test-admin-token"}
