from __future__ import annotations

from pathlib import Path
import json
import sqlite3

import pytest

from scripts.migrate import migrate

ROOT = Path(__file__).resolve().parents[1]


def test_migration_is_idempotent(tmp_path: Path):
    url = f"sqlite:///{(tmp_path / 'site.db').as_posix()}"
    migrate(url, ROOT / "db" / "schema.sql", ROOT / "db" / "seed.sql")
    with sqlite3.connect(tmp_path / "site.db") as connection:
        tiers_after_first = connection.execute("SELECT COUNT(*) FROM license_tiers").fetchone()[0]
        assert tiers_after_first >= 4
    migrate(url, ROOT / "db" / "schema.sql", ROOT / "db" / "seed.sql")
    with sqlite3.connect(tmp_path / "site.db") as connection:
        # 多租户迁移开启时会追加 professional 档；幂等判据是第二次不再增加，
        # 而不是把档位数量写死成某一环境的种子行数。
        assert connection.execute("SELECT COUNT(*) FROM license_tiers").fetchone()[0] == tiers_after_first
        assert connection.execute("SELECT COUNT(*) FROM campaigns").fetchone()[0] == 1
        assert connection.execute("SELECT COUNT(*) FROM assets").fetchone()[0] == 0


def test_migration_upgrades_legacy_visibility_and_feature_keys(tmp_path: Path):
    database = tmp_path / "legacy.db"
    schema = (ROOT / "db" / "schema.sql").read_text(encoding="utf-8")
    legacy = schema.replace("    feature_keys_json TEXT NOT NULL DEFAULT '[]',\n", "").replace("    visibility TEXT NOT NULL DEFAULT 'public' CHECK (visibility IN ('public', 'private', 'organization')),\n", "")
    with sqlite3.connect(database) as connection:
        connection.executescript(legacy)
        connection.execute(
            "INSERT INTO assets (id, kind, license, min_kernel, name, version, original_filename, stored_filename, size, sha256, created_at) "
            "VALUES ('legacy', 'case', 'MIT', '0.2.20', '旧资产', '1', 'old.zip', 'old.zip', 0, ?, '2026-11-04')",
            ("0" * 64,),
        )
    url = f"sqlite:///{database.as_posix()}"
    migrate(url, ROOT / "db" / "schema.sql", ROOT / "db" / "seed.sql")
    with sqlite3.connect(database) as connection:
        asset_columns = {row[1] for row in connection.execute("PRAGMA table_info(assets)")}
        tier_columns = {row[1] for row in connection.execute("PRAGMA table_info(license_tiers)")}
        assert "visibility" in asset_columns
        assert "feature_keys_json" in tier_columns
        assert connection.execute("SELECT visibility FROM assets WHERE id='legacy'").fetchone()[0] == "public"
        # support.commercial 只登记为恒禁用保留键，不再随档位签发。
        keys = json.loads(connection.execute("SELECT feature_keys_json FROM license_tiers WHERE id='personal_commercial'").fetchone()[0])
        assert keys == ["market.private.read", "market.private.download"]
        assert "support.commercial" not in keys


def test_migration_rolls_back_on_failure(tmp_path: Path):
    schema = tmp_path / "bad-schema.sql"
    seed = tmp_path / "empty-seed.sql"
    schema.write_text("CREATE TABLE must_rollback (id INTEGER);\nINVALID SQL;\n", encoding="utf-8")
    seed.write_text("", encoding="utf-8")
    url = f"sqlite:///{(tmp_path / 'site.db').as_posix()}"
    with pytest.raises(sqlite3.Error):
        migrate(url, schema, seed)
    with sqlite3.connect(tmp_path / "site.db") as connection:
        table = connection.execute("SELECT name FROM sqlite_master WHERE name = 'must_rollback'").fetchone()
    assert table is None
