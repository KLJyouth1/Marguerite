#!/usr/bin/env python3
"""幂等初始化站点 SQLite 数据库。

与启动自动迁移共用 ``app/site_migrate.py`` 的实现（避免双实现漂移）。
手动执行仍有用：``--export`` 会把 campaigns/license-tiers 导出成可写 JSON 副本。
"""
from __future__ import annotations

import argparse
import os
from pathlib import Path
import sqlite3
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from app.db import sqlite_path  # noqa: E402
from app.site_migrate import assert_site_schema, migrate_site_schema  # noqa: E402


def migrate(database_url: str, schema_path: Path, seed_path: Path) -> None:
    path = sqlite_path(database_url)
    path.parent.mkdir(parents=True, exist_ok=True)
    connection = sqlite3.connect(path)
    # 与 app.multitenant.db 的连接保持同一种行形状：迁移代码按列名读取，
    # 这里不设 row_factory 会把列名读取退化成下标。
    connection.row_factory = sqlite3.Row
    try:
        connection.execute("PRAGMA foreign_keys = ON")
        connection.execute("BEGIN IMMEDIATE")
        migrate_site_schema(connection, schema_path=schema_path, seed_path=seed_path)
        from app.marketplace.db import migrate_marketplace
        from app.ecosystem.db import migrate_ecosystem

        migrate_marketplace(connection)
        migrate_ecosystem(connection)
        if os.environ.get("MARGUERITE_MULTITENANT_ENABLED", "false").lower() == "true":
            from app.multitenant.db import migrate_connection

            migrate_connection(connection)
        assert_site_schema(connection)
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
