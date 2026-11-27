"""网关迁移入口。所有表都以 ``gw_`` 前缀，幂等创建。

版本门必须是**真门**：``gw_schema_migrations`` 里的一行只证明「这套 DDL 曾经跑过」，
不证明「表现在还在」。原地删除表、换库、手工 restore 之后版本行仍可能存在，
此时若只凭版本行跳过，就会长期带着缺表的库运行。因此跳过条件要求
**版本行存在 且 核心表齐全**，两者缺一即整体重跑（DDL 幂等，重跑无副作用）。
"""
from __future__ import annotations

from pathlib import Path

from app.multitenant.util import now_ms

SQL_PATH = Path(__file__).with_name("migrations") / "001_gateway.sql"
VERSION = "001_gateway"
#: 用于判断「库结构是否真的就位」的最小表集合（含版本表本身）。
CORE_TABLES = ("gw_channels", "gw_schema_migrations")


def _tables_present(connection) -> bool:
    rows = connection.execute("SELECT name FROM sqlite_master WHERE type='table'").fetchall()
    present = {row[0] for row in rows}
    return all(name in present for name in CORE_TABLES)


def _applied(connection) -> bool:
    row = connection.execute(
        "SELECT 1 AS present FROM gw_schema_migrations WHERE version=?", (VERSION,)
    ).fetchone()
    return row is not None


def _ensure_columns(connection) -> None:
    """03 档位权益：渠道归属（NULL=平台共享渠道，非 NULL=组织专属渠道）。"""
    if getattr(connection, "dialect", "sqlite") == "postgres":
        connection.execute("ALTER TABLE gw_channels ADD COLUMN IF NOT EXISTS org_id TEXT")
        return
    columns = {row[1] for row in connection.execute("PRAGMA table_info(gw_channels)").fetchall()}
    if "org_id" not in columns:
        connection.execute("ALTER TABLE gw_channels ADD COLUMN org_id TEXT")


def migrate_gateway(database) -> None:
    with database.transaction() as connection:
        if _tables_present(connection) and _applied(connection):
            _ensure_columns(connection)
            return
        raw = SQL_PATH.read_text(encoding="utf-8")
        raw = "\n".join(line for line in raw.splitlines() if not line.strip().startswith("--"))
        statements = [chunk.strip() for chunk in raw.split(";") if chunk.strip()]
        for statement in statements:
            connection.execute(statement)
        _ensure_columns(connection)
        connection.execute(
            "INSERT OR IGNORE INTO gw_schema_migrations(version,applied_at_ms) VALUES(?,?)",
            (VERSION, now_ms()),
        )
