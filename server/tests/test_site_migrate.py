"""站点层自动迁移的契约测试。

覆盖三条红线：
1. 空库首启必须一次性建齐 18 张站点表，且 ``ensure_owner`` 能落库（顺序正确）；
2. seed 不得覆盖运营在后台改过的档位权益；
3. 残缺库与非法 seed 必须 fail-closed，而不是带病启动。
"""
from __future__ import annotations

from pathlib import Path
import json
import sqlite3

import pytest

from app.gateway.db import migrate_gateway
from app.site_migrate import (
    REQUIRED_TABLES,
    assert_site_schema,
    migrate_site_schema,
    missing_tables,
)

ROOT = Path(__file__).resolve().parents[1]


def _connect(path: Path) -> sqlite3.Connection:
    connection = sqlite3.connect(path)
    connection.execute("PRAGMA foreign_keys = ON")
    return connection


def test_empty_database_gets_all_site_tables(tmp_path: Path):
    connection = _connect(tmp_path / "site.db")
    try:
        connection.execute("BEGIN IMMEDIATE")
        migrate_site_schema(connection)
        connection.commit()

        present = {
            row[0]
            for row in connection.execute("SELECT name FROM sqlite_master WHERE type='table'")
        }
        assert set(REQUIRED_TABLES) <= present, f"缺表: {sorted(set(REQUIRED_TABLES) - present)}"
        assert missing_tables(connection) == []
        assert_site_schema(connection)

        assert connection.execute("SELECT COUNT(*) FROM license_tiers").fetchone()[0] == 4
        assert connection.execute("SELECT COUNT(*) FROM campaigns").fetchone()[0] == 1
    finally:
        connection.close()


def test_migration_twice_is_idempotent(tmp_path: Path):
    connection = _connect(tmp_path / "site.db")
    try:
        for _ in range(2):
            connection.execute("BEGIN IMMEDIATE")
            migrate_site_schema(connection)
            connection.commit()
        assert connection.execute("SELECT COUNT(*) FROM license_tiers").fetchone()[0] == 4
        assert connection.execute("SELECT COUNT(*) FROM campaigns").fetchone()[0] == 1
    finally:
        connection.close()


def test_seed_never_overwrites_operator_feature_keys(tmp_path: Path):
    """运营在后台把档位权益改过之后，重启/迁移不得把它冲回 seed 值。

    历史事故：``seed.sql`` 用无条件 ``UPDATE ... SET feature_keys_json=...``
    回写，一旦接入启动自动迁移，每次重启都会抹掉后台配置。
    """
    connection = _connect(tmp_path / "site.db")
    try:
        connection.execute("BEGIN IMMEDIATE")
        migrate_site_schema(connection)
        connection.commit()

        connection.execute(
            "UPDATE license_tiers SET feature_keys_json=? WHERE id='personal_commercial'",
            (json.dumps(["custom.feature"]),),
        )
        connection.commit()

        connection.execute("BEGIN IMMEDIATE")
        migrate_site_schema(connection)
        connection.commit()

        raw = connection.execute(
            "SELECT feature_keys_json FROM license_tiers WHERE id='personal_commercial'"
        ).fetchone()[0]
        assert json.loads(raw) == ["custom.feature"]
    finally:
        connection.close()


def test_seed_rejects_non_idempotent_statement(tmp_path: Path):
    """非幂等 seed 必须炸出来，而不是被静默跳过（静默跳过 = 长期漏报）。"""
    schema = ROOT / "db" / "schema.sql"
    bad_seed = tmp_path / "bad-seed.sql"
    bad_seed.write_text(
        "-- 注释不参与判定\nUPDATE license_tiers SET note='被改写';\n", encoding="utf-8"
    )
    connection = _connect(tmp_path / "site.db")
    try:
        with pytest.raises(sqlite3.Error, match="INSERT OR IGNORE"):
            migrate_site_schema(connection, schema_path=schema, seed_path=bad_seed)
    finally:
        connection.rollback()
        connection.close()


def test_assert_site_schema_fails_closed_on_partial_database(tmp_path: Path):
    """残缺库（现场库曾经 47 张表里一张站点表都没有）必须拒绝启动。"""
    connection = _connect(tmp_path / "partial.db")
    try:
        connection.execute("CREATE TABLE admin_users (id TEXT PRIMARY KEY)")
        connection.commit()
        missing = missing_tables(connection)
        assert "license_tiers" in missing
        with pytest.raises(RuntimeError, match="站点库残缺"):
            assert_site_schema(connection)
    finally:
        connection.close()


def test_gateway_version_row_without_tables_triggers_rebuild(tmp_path: Path):
    """版本行只是「曾经跑过」，不是「表还在」——两者缺一都必须重建。"""
    from app.multitenant.db import Database

    database = Database(f"sqlite:///{(tmp_path / 'gw.db').as_posix()}", busy_timeout_ms=30_000)
    try:
        migrate_gateway(database)
        with database.transaction() as connection:
            connection.execute("DROP TABLE gw_channels")
        migrate_gateway(database)
        with database.connection() as connection:
            tables = {
                row[0]
                for row in connection.execute("SELECT name FROM sqlite_master WHERE type='table'")
            }
        assert "gw_channels" in tables
    finally:
        database.close()


def test_auto_migrate_disabled_does_not_create_database(tmp_path: Path, monkeypatch: pytest.MonkeyPatch):
    """运维显式关闭自动迁移时，绝不替它建库（保留「健康检查不建库」语义）。"""
    database = tmp_path / "off" / "site.db"
    monkeypatch.setenv("MARGUERITE_AUTO_MIGRATE", "false")
    monkeypatch.setenv("DATABASE_URL", f"sqlite:///{database.as_posix()}")
    monkeypatch.setenv("ADMIN_PASSWORD_HASH", "")
    monkeypatch.setenv("ADMIN_TOKEN", "test-admin-token")
    monkeypatch.setenv("PAGE_WHITELIST_FILE", str(tmp_path / "pages.json"))
    monkeypatch.setenv("UPLOAD_DIR", str(tmp_path / "uploads"))
    from app.main import create_app

    create_app()
    assert not database.exists()
