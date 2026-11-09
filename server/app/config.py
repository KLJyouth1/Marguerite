from __future__ import annotations

import os
from pathlib import Path

from .envfile import env_path, read_env

ROOT = Path(__file__).resolve().parents[1]


def load_env_file() -> None:
    for key, value in read_env().items():
        if key and key not in os.environ:
            os.environ[key] = value.strip()


def _absolute(value: str) -> Path:
    path = Path(value)
    return path if path.is_absolute() else ROOT / path


class Settings:
    def __init__(self) -> None:
        self.database_url = os.environ.get("DATABASE_URL", f"sqlite:///{(ROOT / 'data' / 'site.db').as_posix()}")
        self.upload_dir = _absolute(os.environ.get("UPLOAD_DIR", "uploads"))
        self.page_whitelist_file = _absolute(os.environ.get("PAGE_WHITELIST_FILE", "config/pages.json"))
        self.campaigns_json_file = _absolute(os.environ.get("CAMPAIGNS_JSON_FILE", "data/campaigns.json"))
        self.license_tiers_json_file = _absolute(os.environ.get("LICENSE_TIERS_JSON_FILE", "data/license-tiers.json"))
        self.admin_token = os.environ.get("ADMIN_TOKEN", "")
        self.admin_password_hash = os.environ.get("ADMIN_PASSWORD_HASH", "")
        self.session_secret = os.environ.get("SESSION_SECRET", "")
        self.cookie_secure = os.environ.get("COOKIE_SECURE", "auto").lower()
        self.privacy_salt = os.environ.get("PRIVACY_SALT", "")
        self.site_base_url = os.environ.get("SITE_BASE_URL", "").strip().rstrip("/")
        self.multitenant_enabled = os.environ.get("MARGUERITE_MULTITENANT_ENABLED", "false").lower() == "true"
        self.license_private_key = os.environ.get("LICENSE_PRIVATE_KEY", "")
        self.license_public_key = os.environ.get("LICENSE_PUBLIC_KEY", "")
        self.license_key_id = os.environ.get("LICENSE_KEY_ID") or "marguerite-2026-11"
        self.site_env_file = env_path()
        self.host = os.environ.get("HOST", "127.0.0.1")
        self.port = int(os.environ.get("PORT", "18800"))
        self.version = (ROOT / "VERSION").read_text(encoding="utf-8").strip()


load_env_file()
