from __future__ import annotations

import base64
import json
from pathlib import Path
import sqlite3
import sys

import pytest
from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding, NoEncryption, PrivateFormat, PublicFormat
from fastapi.testclient import TestClient

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from scripts.migrate import migrate  # noqa: E402
from app.auth import admin_key_fingerprint, hash_password  # noqa: E402

# 测试专用固定密钥；真实部署由 admin_keys bootstrap/owner 后台生成。
TEST_ADMIN_KEY = "K" * 168


@pytest.fixture
def client(tmp_path: Path, monkeypatch: pytest.MonkeyPatch):
    database = tmp_path / "data" / "site.db"
    pages = tmp_path / "pages.json"
    pages.write_text(json.dumps(["/index.html", "/index.en.html"]), encoding="utf-8")
    monkeypatch.setenv("DATABASE_URL", f"sqlite:///{database.as_posix()}")
    monkeypatch.setenv("UPLOAD_DIR", str(tmp_path / "uploads"))
    monkeypatch.setenv("MARKET_UPLOAD_DIR", str(tmp_path / "uploads" / "market"))
    monkeypatch.setenv("PAGE_WHITELIST_FILE", str(pages))
    monkeypatch.setenv("ADMIN_TOKEN", "test-admin-token")
    # 测试不能继承开发机 .env 里的超管用户名/绑定邮箱，否则 owner 行会被改名，
    # 或管理员口令 API 被前台会话门禁拦住。
    monkeypatch.setenv("ADMIN_USERNAME", "owner")
    monkeypatch.setenv("ADMIN_EMAIL", "")
    monkeypatch.setenv("ADMIN_PASSWORD_HASH", hash_password("test-password"))
    monkeypatch.setenv("SESSION_SECRET", "test-session-secret")
    # 沙箱支付密钥与 HTTP 测试里的签名保持一致；缺失时服务会 fail-closed（503）。
    monkeypatch.setenv("SANDBOX_PAYMENT_SECRET", "marguerite-sandbox-only")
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
        # 新安全模型要求所有者先持有 168 位第二因子；测试在应用启动后注入固定哈希。
        with sqlite3.connect(database) as connection:
            connection.execute(
                "UPDATE admin_users SET key_hash=?, key_fingerprint=?, key_issued_at=? WHERE username='owner'",
                (hash_password(TEST_ADMIN_KEY), admin_key_fingerprint(TEST_ADMIN_KEY), "2026-11-22T00:00:00+08:00"),
            )
            connection.commit()
        test_client.app.state.test_admin_key = TEST_ADMIN_KEY
        yield test_client


@pytest.fixture
def auth_headers() -> dict[str, str]:
    return {"Authorization": "Bearer test-admin-token"}
