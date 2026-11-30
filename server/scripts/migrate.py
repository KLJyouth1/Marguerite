#!/usr/bin/env python3
"""幂等初始化站点数据库（SQLite 或 MySQL）。

与启动自动迁移共用 ``app/site_migrate.py`` 的实现（避免双实现漂移）。
手动执行仍有用：``--export`` 会把 campaigns/license-tiers 导出成可写 JSON 副本。
MySQL 上每条语句经 ``app.db.connect`` 返回的 Connection 包装翻译
（见 ``app/sqlcompat.py``）；SQLite 路径行为与旧版一致。
"""
from __future__ import annotations

import argparse
import os
from pathlib import Path
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from app import sqlcompat  # noqa: E402
from app.db import connect, sqlite_path  # noqa: E402
from app.site_migrate import assert_site_schema, migrate_site_schema  # noqa: E402


def migrate(database_url: str, schema_path: Path, seed_path: Path) -> None:
    params = sqlcompat.parse_database_url(database_url)
    if params["dialect"] == "sqlite":
        path = sqlite_path(database_url)
        path.parent.mkdir(parents=True, exist_ok=True)
    connection = connect(database_url)
    try:
        if params["dialect"] == "sqlite":
            connection.execute("PRAGMA foreign_keys = ON")
        # MySQL 上由 Connection.execute 翻译成 START TRANSACTION。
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


def _display_url(database_url: str) -> str:
    """可打印的库地址：MySQL 密码打码，绝不输出明文口令。"""
    params = sqlcompat.parse_database_url(database_url)
    if params["dialect"] == "sqlite":
        return str(sqlite_path(database_url))
    return f"mysql://{params['user']}@{params['host']}:{params['port']}/{params['database']}"


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(description="幂等初始化官网数据库（SQLite 或 MySQL）；任何语句失败都会回滚")
    parser.add_argument("--database-url", default=os.environ.get("DATABASE_URL", f"sqlite:///{(ROOT / 'data' / 'site.db').as_posix()}"))
    parser.add_argument("--schema", type=Path, default=ROOT / "db" / "schema.sql")
    parser.add_argument("--seed", type=Path, default=ROOT / "db" / "seed.sql")
    parser.add_argument("--export", action="store_true", help="初始化后导出 campaigns/license-tiers 可写 JSON 副本")
    args = parser.parse_args()
    try:
        migrate(args.database_url, args.schema, args.seed)
    except Exception as exc:
        print(f"migrate: 失败: {type(exc).__name__}: {exc}", file=sys.stderr)
        return 1
    if args.export:
        from contextlib import closing
        from app.db import connect
        from app.storage import export_campaigns, export_license_tiers
        with closing(connect(args.database_url)) as connection:
            export_campaigns(connection, Path(os.environ.get("CAMPAIGNS_JSON_FILE", str(ROOT / "data" / "campaigns.json"))))
            export_license_tiers(connection, Path(os.environ.get("LICENSE_TIERS_JSON_FILE", str(ROOT / "data" / "license-tiers.json"))))
    print(f"database_ready={_display_url(args.database_url)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
