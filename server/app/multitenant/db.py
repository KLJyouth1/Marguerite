from __future__ import annotations

from contextlib import contextmanager
import os
from pathlib import Path
import re
import sqlite3
from typing import Iterator

from .. import sqlcompat
from ..sqlcompat import (
    MYSQL_DDL_IDEMPOTENT_CODES,
    CursorWrapper,
    normalize_rowcount,
    parse_database_url,
    replace_placeholders,
    split_statements,
    translate_error,
    translate_sql,
)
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
    ("011_finance_ledger", MIGRATIONS_DIR / "011_finance_ledger.sql"),
    ("012_deferred_debts", MIGRATIONS_DIR / "012_deferred_debts.sql"),
    ("013_balance_floor_zero", MIGRATIONS_DIR / "013_balance_floor_zero.sql"),
    ("014_payouts", MIGRATIONS_DIR / "014_payouts.sql"),
)
APPEND_ONLY_TABLES = (
    "mt_quota_ledger", "mt_metering_ledger", "mt_payment_events", "mt_audit_log",
    "mtq_quality_budget_ledger", "mtq_quality_receipts", "mtq_calibration_baselines", "mtq_reuse_audit",
    "mt_ledger_entries", "mt_order_transitions", "mt_feature_changes", "mt_fulfillment_receipts",
    "mt_credit_ledger",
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
    # MySQL 与 SQLite 走同一份触发器 DDL：Connection.execute 在 mysql
    # 方言下把 CREATE TRIGGER ... RAISE 翻译成 DROP + CREATE SIGNAL，
    # 因此这里不需要单独的 mysql 分支；只有 PostgreSQL 需要 plpgsql。
    if wrapped.dialect in ("sqlite", "mysql"):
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
    """在同一调用方事务内执行共同迁移；SQLite/PostgreSQL/MySQL 共用迁移文件。

    MySQL 上每条语句都经 Connection.execute 翻译（sqlcompat），迁移文件
    本身仍是 SQLite 方言；迁移后不做 PRAGMA foreign_key_check（MySQL
    没有等价命令，InnoDB 在写入时强制外键），完整性由
    scripts/migrate_mysql.py verify 校验行数与校验和。
    """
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
    # MySQL：无等价的全库外键校验命令；InnoDB 在写入时强制外键，
    # 迁移完整性由 scripts/migrate_mysql.py verify 校验。


class Connection:
    """数据库连接包装：三种方言的唯一 choke point。

    - sqlite：直接透传原生 ``sqlite3`` 连接（行为零改动）。
    - postgres：沿用原有的 ``?`` → ``%s`` 替换（现为字面量感知版本，
      对现有 SQL 输出一致），其余透传。
    - mysql：每条语句经 ``sqlcompat.translate_sql`` 翻译后执行；
      行包成 ``CompatRow``（与 sqlite3.Row 一样支持下标与列名）；
      rowcount 按 ``normalize_rowcount`` 归一；PyMySQL 异常映射成
      ``sqlite3`` 异常，让现有 ``except sqlite3.*`` 继续生效。
    """

    def __init__(self, raw, dialect: str) -> None:
        self.raw = raw
        self.dialect = dialect

    def execute(self, sql: str, params=()):
        if self.dialect == "sqlite":
            return self.raw.execute(sql, tuple(params))
        if self.dialect == "postgres":
            return self.raw.execute(replace_placeholders(sql), tuple(params))
        statements = translate_sql(sql, "mysql")
        kind = _translation_kind(sql)
        last_cursor = None
        for index, statement in enumerate(statements):
            query = replace_placeholders(statement)
            is_last = index == len(statements) - 1
            stmt_params = tuple(params) if is_last else ()
            try:
                cursor = self.raw.cursor()
                cursor.execute(query, stmt_params)
            except Exception as exc:
                # DDL 幂等容忍：迁移重跑时“对象已存在”不报错（1050/1060/
                # 1061/1068）；其它错误一律映射后抛出。
                if _is_mysql_ddl(statement) and _mysql_error_code(exc) in MYSQL_DDL_IDEMPOTENT_CODES:
                    continue
                raise translate_error(exc) from exc
            last_cursor = cursor
        if last_cursor is None:
            # 语句被翻译层跳过（如空语句）或 DDL 被幂等容忍：返回一个
            # 未执行的游标，fetchone() -> None、fetchall() -> []。
            return CursorWrapper(self.raw.cursor())
        return CursorWrapper(
            last_cursor,
            rowcount_override=normalize_rowcount(kind, last_cursor.rowcount),
        )

    def executescript(self, script: str) -> None:
        """执行多条语句的脚本（buyer_identity.ensure_schema 用它建表）。

        sqlite：透传原生 executescript（保留其隐式提交语义，调用方
        已在 BEGIN 之前建表，见 license_api._IdentityConnection 的注释）。
        mysql：按 sqlite3.complete_statement 切分后逐条翻译执行。
        """
        if self.dialect == "sqlite":
            return self.raw.executescript(script)
        if self.dialect == "mysql":
            for statement in split_statements(script):
                self.execute(statement)
            return None
        raise ValueError("executescript 仅支持 sqlite 与 mysql")

    def commit(self):
        return self.raw.commit()

    def rollback(self):
        return self.raw.rollback()

    def close(self):
        return self.raw.close()


def _translation_kind(sql: str) -> str:
    """按原始 SQL 判定 rowcount 归一的种类（见 sqlcompat.normalize_rowcount）。"""
    upper = sql.upper()
    if "ON CONFLICT" in upper:
        if re.search(r"DO\s+UPDATE\s+SET", upper):
            return "upsert-do-update"
        return "upsert-do-nothing"
    if re.match(r"\s*INSERT\s+OR\s+REPLACE\b", sql, re.IGNORECASE):
        return "replace"
    if re.match(r"\s*INSERT\s+OR\s+IGNORE\b", sql, re.IGNORECASE):
        return "insert-ignore"
    return "plain"


def _is_mysql_ddl(statement: str) -> bool:
    return re.match(r"\s*(CREATE|ALTER|DROP)\b", statement, re.IGNORECASE) is not None


def _mysql_error_code(exc: BaseException):
    args = getattr(exc, "args", None) or ()
    return args[0] if args and isinstance(args[0], int) else None


class Database:
    def __init__(self, url: str, busy_timeout_ms: int = DEFAULT_BUSY_TIMEOUT_MS) -> None:
        self.url = url
        self.busy_timeout_ms = busy_timeout_ms
        parsed = parse_database_url(url)
        self.dialect = parsed["dialect"]
        self._url_params = parsed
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
        if self.dialect == "postgres":
            try:
                import psycopg
                from psycopg.rows import dict_row
            except ImportError as exc:
                raise RuntimeError("PostgreSQL 需要可选依赖 psycopg 3；当前未安装") from exc
            raw = psycopg.connect(self.url, row_factory=dict_row, autocommit=True)
            return Connection(raw, self.dialect)
        if self.dialect == "mysql":
            try:
                import pymysql
            except ImportError as exc:
                raise RuntimeError(
                    "MySQL 方言需要 PyMySQL（pip install PyMySQL==1.2.4）；"
                    "SQLite 默认路径不需要它"
                ) from exc
            params = self._url_params
            try:
                # autocommit=True 是刻意选择：SQLite 侧用 isolation_level=None
                #（每条语句自动提交），事务由 transaction()/migrate() 显式
                # BEGIN/START TRANSACTION 界定；MySQL 用 autocommit=True
                # 才能复刻同一语义，否则 connection() 上下文里的写入会在
                # close 时被悄悄回滚。PyMySQL 默认不自动提交，不要去掉。
                raw = pymysql.connect(
                    host=params["host"],
                    port=params["port"],
                    user=params["user"],
                    password=params["password"],
                    database=params["database"],
                    charset=params["charset"],
                    autocommit=True,
                    connect_timeout=10,
                    read_timeout=30,
                    write_timeout=30,
                )
            except Exception as exc:
                raise translate_error(exc) from exc
            return Connection(raw, self.dialect)
        raise ValueError("仅支持 sqlite:///、postgresql:// 或 mysql:// 数据库地址")

    def connect(self) -> Connection:
        """返回一个连接（调用方负责 close；app.db.connect 用它）。"""
        return self._connect()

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
            # MySQL 上 "BEGIN" 由 Connection.execute 翻译成 START TRANSACTION。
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

