"""迁移改名不得重放：LEGACY_VERSION_ALIASES 的回归测试。

背景（实测 server/data/site.db）：两个迁移文件从
``013_deferred_debts.sql`` / ``014_balance_floor_zero.sql`` 改号为
``012_deferred_debts.sql`` / ``013_balance_floor_zero.sql`` 后，版本键跟着变，
旧库认不出旧键，于是同一份 DDL 在 13 小时后被当成「未应用」又跑了一遍。

这里钉住两条不变量：
1. 新库：mt_schema_migrations 恰等于注册表版本键集合（不额外插别名行）；
2. 旧库（只有历史键）：再次迁移只补登记新键、沿用旧时间戳，**不执行**改名后的 SQL。
"""
from __future__ import annotations

from pathlib import Path

import pytest

from app.multitenant import db as db_module
from app.multitenant.db import LEGACY_VERSION_ALIASES, MIGRATIONS, Database

LEGACY_MS = 1764594073000
RENAMED = {
    "012_deferred_debts": "013_deferred_debts",
    "013_balance_floor_zero": "014_balance_floor_zero",
}


@pytest.fixture()
def fresh_db(tmp_path: Path):
    database = Database(f"sqlite:///{(tmp_path / 'mt.db').as_posix()}")
    database.migrate()
    return database


def _versions(database) -> dict[str, int]:
    with database.transaction() as connection:
        return {
            str(row[0]): int(row[1])
            for row in connection.execute(
                "SELECT version, applied_at_ms FROM mt_schema_migrations"
            )
        }


def test_alias_table_only_points_at_renamed_versions():
    """别名必须挂在真实存在的注册版本上，避免成为永不命中的死条目。"""
    registry = {version for version, _path in MIGRATIONS}
    for canonical, legacy_keys in LEGACY_VERSION_ALIASES.items():
        assert canonical in registry, f"别名目标 {canonical} 不在 MIGRATIONS"
        assert legacy_keys, f"{canonical} 的别名列表为空"
        assert canonical not in legacy_keys
    assert set(RENAMED) <= set(LEGACY_VERSION_ALIASES)


def test_fresh_db_has_exactly_the_registry_versions(fresh_db):
    assert set(_versions(fresh_db)) == {version for version, _path in MIGRATIONS}


def test_legacy_keys_are_backfilled_without_replaying_sql(fresh_db, monkeypatch):
    with fresh_db.transaction() as connection:
        connection.execute(
            "DELETE FROM mt_schema_migrations WHERE version IN (?,?)", tuple(RENAMED)
        )
        for canonical, legacy in RENAMED.items():
            connection.execute(
                "INSERT INTO mt_schema_migrations(version,applied_at_ms) VALUES(?,?)",
                (legacy, LEGACY_MS),
            )

    executed: list[str] = []
    original = db_module._statements

    def recording_statements(path):
        executed.append(path.name)
        yield from original(path)

    monkeypatch.setattr(db_module, "_statements", recording_statements)
    fresh_db.migrate()

    versions = _versions(fresh_db)
    for canonical, legacy in RENAMED.items():
        assert versions[canonical] == LEGACY_MS, "新键必须沿用旧时间戳（证明未重放）"
        assert versions[legacy] == LEGACY_MS, "历史键应保留，便于追溯"
    assert not (set(executed) & {"012_deferred_debts.sql", "013_balance_floor_zero.sql"}), (
        f"改名后的 SQL 被重放了：{sorted(set(executed))}"
    )
