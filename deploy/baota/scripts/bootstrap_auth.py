#!/usr/bin/env python3
from __future__ import annotations

import argparse
import base64
import hashlib
import secrets
import sys
from pathlib import Path

from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
from cryptography.hazmat.primitives.serialization import Encoding, NoEncryption, PrivateFormat, PublicFormat

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from app.auth import hash_password  # noqa: E402
from app.envfile import read_env, update_env  # noqa: E402


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser()
    parser.add_argument("--token-only", action="store_true", help="安装阶段只生成 API token 与隐私盐，不生成后台口令")
    args = parser.parse_args()
    current = read_env()
    updates = {}
    generated_password = None
    if not args.token_only and not current.get("ADMIN_PASSWORD_HASH"):
        generated_password = secrets.token_urlsafe(18)
        updates["ADMIN_PASSWORD_HASH"] = hash_password(generated_password)
    if not current.get("ADMIN_TOKEN"):
        updates["ADMIN_TOKEN"] = secrets.token_urlsafe(36)
    if not current.get("PRIVACY_SALT"):
        updates["PRIVACY_SALT"] = secrets.token_urlsafe(36)
    if not current.get("LICENSE_PRIVATE_KEY") or not current.get("LICENSE_PUBLIC_KEY"):
        private_key = Ed25519PrivateKey.generate()
        private_raw = private_key.private_bytes(Encoding.Raw, PrivateFormat.Raw, NoEncryption())
        public_raw = private_key.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)
        updates["LICENSE_PRIVATE_KEY"] = base64.urlsafe_b64encode(private_raw).decode("ascii").rstrip("=")
        updates["LICENSE_PUBLIC_KEY"] = base64.urlsafe_b64encode(public_raw).decode("ascii").rstrip("=")
    if not current.get("LICENSE_KEY_ID"):
        encoded_public = updates.get("LICENSE_PUBLIC_KEY") or current["LICENSE_PUBLIC_KEY"]
        public_raw = base64.urlsafe_b64decode(encoded_public + "=" * (-len(encoded_public) % 4))
        updates["LICENSE_KEY_ID"] = "marguerite-" + hashlib.sha256(public_raw).hexdigest()[:12]
    if updates:
        update_env(updates)
    if generated_password is not None:
        print("首次启动管理员口令（仅显示这一次，请立即保存；明文未写入 .env）：")
        print(generated_password)
    print("admin_auth_ready=true")
    print("license_signing_ready=true")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
