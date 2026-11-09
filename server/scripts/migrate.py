#!/usr/bin/env python3
from __future__ import annotations

import argparse
import os
from pathlib import Path
import sqlite3
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from app.db import sqlite_path  # noqa: E402


def sql_statements(text: str):
    buffer = ""
    for line in text.splitlines(keepends=True):
        buffer += line
        if sqlite3.complete_statement(buffer):
            if buffer.strip():
                yield buffer
            buffer = ""
    if buffer.strip():
        raise sqlite3.Error("SQL 语句不完整")


def ensure_added_columns(connection: sqlite3.Connection) -> None:
    asset_columns = {row[1] for row in connection.execute("PRAGMA table_info(assets)")}
    if "visibility" not in asset_columns:
        connection.execute("ALTER TABLE assets ADD COLUMN visibility TEXT NOT NULL DEFAULT 'public' CHECK (visibility IN ('public', 'private', 'organization'))")
    tier_columns = {row[1] for row in connection.execute("PRAGMA table_info(license_tiers)")}
    if "feature_keys_json" not in tier_columns:
        connection.execute("ALTER TABLE license_tiers ADD COLUMN feature_keys_json TEXT NOT NULL DEFAULT '[]'")
    email_columns = {row[1] for row in connection.execute("PRAGMA table_info(email_messages)")}
    if "base_url_snapshot" not in email_columns:
        connection.execute("ALTER TABLE email_messages ADD COLUMN base_url_snapshot TEXT NOT NULL DEFAULT ''")


def migrate(database_url: str, schema_path: Path, seed_path: Path) -> None:
    path = sqlite_path(database_url)
    path.parent.mkdir(parents=True, exist_ok=True)
    schema = schema_path.read_text(encoding="utf-8")
    seed = seed_path.read_text(encoding="utf-8")
    connection = sqlite3.connect(path)
    try:
        connection.execute("PRAGMA foreign_keys = ON")
        connection.execute("BEGIN IMMEDIATE")
        for statement in sql_statements(schema):
            connection.execute(statement)
        ensure_added_columns(connection)
        if os.environ.get("MARGUERITE_MULTITENANT_ENABLED", "false").lower() == "true":
            from app.multitenant.db import migrate_connection
            migrate_connection(connection)
        for statement in sql_statements(seed):
            connection.execute(statement)
        connection.commit()
    except Exception:
        connection.rollback()
        raise
    finally:
        connection.close()


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="幂等初始化官网 SQLite 数据库；任何语句失败都会回滚")
    parser.add_argument("--database-url", default=os.environ.get("DATABASE_URL", f"sqlite:///{(ROOT / 'data' / 'site.db').as_posix()}"))
    parser.add_argument("--schema", type=Path, default=ROOT / "db" / "schema.sql")
    parser.add_argument("--seed", type=Path, default=ROOT / "db" / "seed.sql")
    parser.add_argument("--export", action="store_true", help="初始化后导出 campaigns/license-tiers 可写 JSON 副本")
    args = parser.parse_args()
    migrate(args.database_url, args.schema, args.seed)
    if args.export:
        from contextlib import closing
        from app.db import connect
        from app.storage import export_campaigns, export_license_tiers
        with closing(connect(args.database_url)) as connection:
            export_campaigns(connection, Path(os.environ.get("CAMPAIGNS_JSON_FILE", str(ROOT / "data" / "campaigns.json"))))
            export_license_tiers(connection, Path(os.environ.get("LICENSE_TIERS_JSON_FILE", str(ROOT / "data" / "license-tiers.json"))))
    print(f"database_ready={sqlite_path(args.database_url)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
