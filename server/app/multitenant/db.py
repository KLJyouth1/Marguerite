from __future__ import annotations

from contextlib import contextmanager
import os
from pathlib import Path
import sqlite3
from typing import Iterator

from .util import now_ms

DEFAULT_BUSY_TIMEOUT_MS = 5_000
MIGRATIONS_DIR = Path(__file__).resolve().parent / "migrations"
SCHEMA = MIGRATIONS_DIR / "001_init.sql"
VERSION = "001_init"
MIGRATIONS = (
    ("001_init", SCHEMA),
    ("002_billing", Path(__file__).resolve().parents[1] / "billing" / "migrations" / "002_billing.sql"),
    ("003_tier_ops", Path(__file__).resolve().parents[1] / "billing" / "migrations" / "003_tier_ops.sql"),
    ("004_user_profile", MIGRATIONS_DIR / "004_user_profile.sql"),
    ("005_quota_ledger_negative_consumed", MIGRATIONS_DIR / "005_quota_ledger_negative_consumed.sql"),
    ("006_feature_single_source", MIGRATIONS_DIR / "006_feature_single_source.sql"),
    # 007/008 是纯 Python 迁移（要按表/列是否存在守卫），没有 SQL 文件。
    ("007_tier_ladder", None),
    ("008_subscription_catalog", None),
    ("009_subscription_quota_reconcile", None),
    ("010_organization_workspace_label", None),
)
APPEND_ONLY_TABLES = (
    "mt_quota_ledger", "mt_metering_ledger", "mt_payment_events", "mt_audit_log",
    "mtq_quality_budget_ledger", "mtq_quality_receipts", "mtq_calibration_baselines", "mtq_reuse_audit",
    "mt_ledger_entries", "mt_order_transitions", "mt_feature_changes", "mt_fulfillment_receipts",
)


def _statements(path: Path) -> Iterator[str]:
    buffer = ""
    for line in path.read_text(encoding="utf-8").splitlines(keepends=True):
        buffer += line
        if sqlite3.complete_statement(buffer):
            if buffer.strip():
                yield buffer.strip()
            buffer = ""
    if buffer.strip():
        raise sqlite3.Error(f"迁移 {path.name} 包含不完整 SQL 语句")


def _row_value(row, key: str):
    return row[key] if isinstance(row, dict) else row[0]


def _applied(wrapped, version: str) -> bool:
    row = wrapped.execute("SELECT 1 AS present FROM mt_schema_migrations WHERE version=?", (version,)).fetchone()
    return row is not None and bool(_row_value(row, "present"))


def _install_append_only_triggers(wrapped) -> None:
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
        return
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


def _seed_plans(wrapped) -> None:
    wrapped.execute(
        """INSERT INTO mt_plans
        (code,version,name,price_minor,currency,token_quota,edg_quota,quota_period,
         token_soft_limit,token_hard_limit,edg_soft_limit,edg_hard_limit,
         token_overage_policy,edg_overage_policy,active,updated_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(code) DO NOTHING""",
        ("cloud_starter", 1, "Creator（个人商用）", 3900, "CNY", 3_000_000, 30_000_000, "month",
         2_400_000, 3_000_000, 24_000_000, 30_000_000, "reject", "reject", 1, now_ms()),
    )


def migrate_connection(connection) -> None:
    """在同一调用方事务内执行共同迁移；SQLite/PostgreSQL 共用迁移文件。"""
    wrapped = connection if isinstance(connection, Connection) else Connection(connection, "sqlite")
    wrapped.execute(
        "CREATE TABLE IF NOT EXISTS mt_schema_migrations "
        "(version TEXT PRIMARY KEY,applied_at_ms BIGINT NOT NULL)"
    )
    for version, path in MIGRATIONS:
        if _applied(wrapped, version):
            continue
        if version == "002_billing":
            from app.billing.migrate import prepare_billing

            prepare_billing(wrapped, wrapped.dialect)
        if version == "006_feature_single_source":
            from app.billing.migrate import prepare_feature_source

            prepare_feature_source(wrapped)
        if version == "007_tier_ladder":
            from app.billing.migrate import prepare_tier_ladder

            prepare_tier_ladder(wrapped)
        if version == "008_subscription_catalog":
            from app.billing.migrate import prepare_subscription_catalog

            prepare_subscription_catalog(wrapped)
        if version == "009_subscription_quota_reconcile":
            from app.billing.migrate import reconcile_subscription_quotas

            reconcile_subscription_quotas(wrapped)
        if version == "010_organization_workspace_label":
            from app.billing.migrate import clarify_organization_workspace

            clarify_organization_workspace(wrapped)
        for statement in (_statements(path) if path is not None else ()):
            wrapped.execute(statement)
        wrapped.execute("INSERT INTO mt_schema_migrations(version,applied_at_ms) VALUES(?,?)", (version, now_ms()))
    _seed_plans(wrapped)
    from app.billing.migrate import seed_billing

    seed_billing(wrapped)
    _install_append_only_triggers(wrapped)
    if wrapped.dialect == "sqlite":
        violations = wrapped.execute("PRAGMA foreign_key_check").fetchall()
        if violations:
            raise sqlite3.Error(f"迁移后外键校验失败：{len(violations)} 条")


class Connection:
    def __init__(self, raw, dialect: str) -> None:
        self.raw = raw
        self.dialect = dialect

    def execute(self, sql: str, params=()):
        if self.dialect == "postgres":
            sql = sql.replace("?", "%s")
        return self.raw.execute(sql, tuple(params))


class Database:
    def __init__(self, url: str, busy_timeout_ms: int = DEFAULT_BUSY_TIMEOUT_MS) -> None:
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
        connection = self._connect()
        try:
            if self.dialect == "sqlite":
                # 重建 mt_orders 时子表可能已有数据，必须在 BEGIN 之前关闭外键。
                connection.execute("PRAGMA foreign_keys=OFF")
            connection.execute("BEGIN IMMEDIATE" if self.dialect == "sqlite" else "BEGIN")
            try:
                migrate_connection(connection)
                connection.raw.commit()
            except Exception:
                connection.raw.rollback()
                raise
            if self.dialect == "sqlite":
                connection.execute("PRAGMA foreign_keys=ON")
                violations = connection.execute("PRAGMA foreign_key_check").fetchall()
                if violations:
                    raise RuntimeError(f"迁移后外键校验失败：{len(violations)} 条")
        finally:
            if self.dialect == "sqlite":
                try:
                    connection.execute("PRAGMA foreign_keys=ON")
                except Exception:
                    pass
            connection.raw.close()

    def migrate_postgres_from_env(self) -> None:
        dsn = os.environ.get("MT_POSTGRES_DSN", "")
        if not dsn:
            raise RuntimeError("MT_POSTGRES_DSN 未设置；PostgreSQL 迁移必须显式提供真实实例")
        if self.dialect != "postgres":
            raise RuntimeError("当前 Database 不是 PostgreSQL；请用 MT_POSTGRES_DSN 创建新连接")
        self.migrate()

    def close(self) -> None:
        self._closed = True
