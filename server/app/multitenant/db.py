from __future__ import annotations

from contextlib import contextmanager
import os
from pathlib import Path
import sqlite3
from typing import Iterator

from .util import now_ms

SCHEMA = Path(__file__).resolve().parent / "migrations" / "001_init.sql"
VERSION = "001_init"
APPEND_ONLY_TABLES = (
    "mt_quota_ledger", "mt_metering_ledger", "mt_payment_events", "mt_audit_log",
    "mtq_quality_budget_ledger", "mtq_quality_receipts", "mtq_calibration_baselines", "mtq_reuse_audit",
)


def _statements() -> Iterator[str]:
    buffer = ""
    for line in SCHEMA.read_text(encoding="utf-8").splitlines(keepends=True):
        buffer += line
        if sqlite3.complete_statement(buffer):
            if buffer.strip():
                yield buffer.strip()
            buffer = ""
    if buffer.strip():
        raise sqlite3.Error("多租户迁移包含不完整 SQL 语句")


def _row_value(row, key: str):
    return row[key] if isinstance(row, dict) else row[0]


def migrate_connection(connection) -> None:
    """在同一调用方事务内执行共同迁移；SQLite/PostgreSQL 共用 001_init.sql。"""
    wrapped = connection if isinstance(connection, Connection) else Connection(connection, "sqlite")
    wrapped.execute(
        "CREATE TABLE IF NOT EXISTS mt_schema_migrations "
        "(version TEXT PRIMARY KEY,applied_at_ms BIGINT NOT NULL)"
    )
    row = wrapped.execute("SELECT 1 AS present FROM mt_schema_migrations WHERE version=?", (VERSION,)).fetchone()
    if row is not None and _row_value(row, "present"):
        return
    for statement in _statements():
        wrapped.execute(statement)
    if wrapped.dialect == "sqlite":
        for table in APPEND_ONLY_TABLES:
            wrapped.execute(
                f"CREATE TRIGGER IF NOT EXISTS {table}_no_update BEFORE UPDATE ON {table} "
                f"BEGIN SELECT RAISE(ABORT,'{table} is append-only'); END"
            )
            wrapped.execute(
                f"CREATE TRIGGER IF NOT EXISTS {table}_no_delete BEFORE DELETE ON {table} "
                f"BEGIN SELECT RAISE(ABORT,'{table} is append-only'); END"
            )
    else:
        wrapped.execute(
            "CREATE OR REPLACE FUNCTION mt_reject_mutation() RETURNS trigger LANGUAGE plpgsql AS $$ "
            "BEGIN RAISE EXCEPTION 'append-only table'; END; $$"
        )
        for table in APPEND_ONLY_TABLES:
            wrapped.execute(f"DROP TRIGGER IF EXISTS {table}_no_update ON {table}")
            wrapped.execute(
                f"CREATE TRIGGER {table}_no_update BEFORE UPDATE ON {table} "
                "FOR EACH ROW EXECUTE FUNCTION mt_reject_mutation()"
            )
            wrapped.execute(f"DROP TRIGGER IF EXISTS {table}_no_delete ON {table}")
            wrapped.execute(
                f"CREATE TRIGGER {table}_no_delete BEFORE DELETE ON {table} "
                "FOR EACH ROW EXECUTE FUNCTION mt_reject_mutation()"
            )
    wrapped.execute(
        """INSERT INTO mt_plans
        (code,version,name,price_minor,currency,token_quota,edg_quota,quota_period,
         token_soft_limit,token_hard_limit,edg_soft_limit,edg_hard_limit,
         token_overage_policy,edg_overage_policy,active,updated_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(code) DO NOTHING""",
        ("cloud_starter", 1, "云端入门包（沙箱）", 1000, "CNY", 10, 100, "month", 8, 10, 80, 100,
         "reject", "reject", 1, now_ms()),
    )
    wrapped.execute("INSERT INTO mt_schema_migrations(version,applied_at_ms) VALUES(?,?)", (VERSION, now_ms()))


class Connection:
    def __init__(self, raw, dialect: str) -> None:
        self.raw = raw
        self.dialect = dialect

    def execute(self, sql: str, params=()):
        if self.dialect == "postgres":
            sql = sql.replace("?", "%s")
        return self.raw.execute(sql, tuple(params))


class Database:
    def __init__(self, url: str, busy_timeout_ms: int = 5_000) -> None:
        self.url = url
        self.busy_timeout_ms = busy_timeout_ms
        self.dialect = "sqlite" if url.startswith("sqlite:///") else "postgres" if url.startswith(("postgresql://", "postgres://")) else ""
        if not self.dialect:
            raise ValueError("仅支持 sqlite:/// 或 postgresql:// 数据库地址")
        self._closed = False
        self._local = None

    def _connect(self) -> Connection:
        if self._closed:
            raise RuntimeError("数据库句柄已关闭")
        if self.dialect == "sqlite":
            path = Path(self.url.removeprefix("sqlite:///"))
            path.parent.mkdir(parents=True, exist_ok=True)
            raw = sqlite3.connect(path, timeout=self.busy_timeout_ms / 1000, isolation_level=None)
            raw.row_factory = sqlite3.Row
            raw.execute("PRAGMA foreign_keys=ON")
            raw.execute(f"PRAGMA busy_timeout={self.busy_timeout_ms}")
            raw.execute("PRAGMA journal_mode=WAL")
            return Connection(raw, self.dialect)
        try:
            import psycopg
            from psycopg.rows import dict_row
        except ImportError as exc:
            raise RuntimeError("PostgreSQL 需要可选依赖 psycopg 3；当前未安装") from exc
        raw = psycopg.connect(self.url, row_factory=dict_row, autocommit=True)
        return Connection(raw, self.dialect)

    @contextmanager
    def connection(self):
        connection = self._connect()
        try:
            yield connection
        finally:
            connection.raw.close()

    @contextmanager
    def transaction(self):
        connection = self._connect()
        try:
            connection.execute("BEGIN IMMEDIATE" if self.dialect == "sqlite" else "BEGIN")
            yield connection
            connection.raw.commit()
        except Exception:
            connection.raw.rollback()
            raise
        finally:
            connection.raw.close()

    def migrate(self) -> None:
        with self.transaction() as connection:
            migrate_connection(connection)

    def migrate_postgres_from_env(self) -> None:
        dsn = os.environ.get("MT_POSTGRES_DSN", "")
        if not dsn:
            raise RuntimeError("MT_POSTGRES_DSN 未设置；PostgreSQL 迁移必须显式提供真实实例")
        if self.dialect != "postgres":
            raise RuntimeError("当前 Database 不是 PostgreSQL；请用 MT_POSTGRES_DSN 创建新连接")
        self.migrate()

    def close(self) -> None:
        self._closed = True
