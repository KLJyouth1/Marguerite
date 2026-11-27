"""部署侧生成管理员 168 位二次密钥文件。

示例：
    cd server
    python -m app.admin_keys bootstrap --username owner --role owner
    python -m app.admin_keys bootstrap --username ops --role operator --password '至少十二位口令'

密钥明文只写入 ``server/data/admin-keys/``（默认被 .gitignore 忽略）或 ``--out``
指定的文件；标准输出只打印路径与指纹，不打印密钥。
"""
from __future__ import annotations

import argparse
from contextlib import closing
from pathlib import Path
import sqlite3
import sys

from .auth import admin_key_file_text, admin_key_fingerprint, generate_admin_key, hash_password, now_iso
from .config import ROOT, Settings
from .db import connect
from .site_migrate import migrate_site_schema


def bootstrap(args: argparse.Namespace) -> int:
    settings = Settings()
    with closing(connect(settings.database_url)) as connection:
        connection.execute("BEGIN IMMEDIATE")
        try:
            migrate_site_schema(connection, apply_seed=False)
            user = connection.execute("SELECT * FROM admin_users WHERE username=?", (args.username,)).fetchone()
            if user is None:
                if not args.password:
                    raise SystemExit("账号不存在；创建新管理员时必须提供 --password（至少 12 位）")
                if len(args.password) < 12:
                    raise SystemExit("管理员口令至少 12 位")
                user_id = "usr_bootstrap"
                connection.execute(
                    "INSERT INTO admin_users (id, username, password_hash, admin_role, created_at) VALUES (?, ?, ?, ?, ?)",
                    (user_id, args.username, hash_password(args.password), args.role, now_iso()),
                )
                user = connection.execute("SELECT * FROM admin_users WHERE id=?", (user_id,)).fetchone()
            elif args.role and args.role != user["admin_role"]:
                connection.execute("UPDATE admin_users SET admin_role=? WHERE id=?", (args.role, user["id"]))
                user = connection.execute("SELECT * FROM admin_users WHERE id=?", (user["id"],)).fetchone()

            key = generate_admin_key()
            fingerprint = admin_key_fingerprint(key)
            at = now_iso()
            connection.execute(
                "UPDATE admin_users SET key_hash=?, key_fingerprint=?, key_issued_at=COALESCE(key_issued_at, ?), key_rotated_at=? WHERE id=?",
                (hash_password(key), fingerprint, at, at, user["id"]),
            )
            connection.execute(
                "UPDATE admin_sessions SET revoked_at=? WHERE admin_user_id=? AND revoked_at IS NULL",
                (at, user["id"]),
            )
            connection.commit()
        except Exception:
            connection.rollback()
            raise

    target = Path(args.out) if args.out else (ROOT / "data" / "admin-keys" / f"{args.username}-{fingerprint}.key")
    if not target.is_absolute():
        target = (ROOT / target).resolve()
    target.parent.mkdir(parents=True, exist_ok=True)
    target.write_text(admin_key_file_text(args.username, user["admin_role"], key, at), encoding="utf-8")
    try:
        target.chmod(0o600)
    except OSError:
        pass
    print(f"ADMIN_KEY_FILE {target}")
    print(f"ADMIN_KEY_FINGERPRINT {fingerprint}")
    print("密钥明文只在该文件中；服务端保存的是 PBKDF2 哈希。")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="生成 Marguerite 管理员 168 位二次密钥文件")
    sub = parser.add_subparsers(dest="command", required=True)
    p = sub.add_parser("bootstrap", help="为管理员生成/轮换二次密钥")
    p.add_argument("--username", default="owner")
    p.add_argument("--role", choices=["owner", "operator", "reviewer"], default="owner")
    p.add_argument("--password", default="", help="仅创建新账号时需要，至少 12 位")
    p.add_argument("--out", default="", help="可选输出路径；默认 server/data/admin-keys/")
    args = parser.parse_args()
    if args.command != "bootstrap":
        parser.error("未知命令")
    return bootstrap(args)


if __name__ == "__main__":
    sys.exit(main())
