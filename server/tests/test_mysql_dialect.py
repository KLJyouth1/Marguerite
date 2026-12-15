"""MySQL 方言兼容层测试（server/tests/test_mysql_dialect.py）。

覆盖：URL 解析、占位符、upsert 翻译（21 条真实语句 + 006 的
INSERT...SELECT 形态）、DDL 翻译（全部已签入的迁移文件 + schema.sql +
seed.sql，含键长与外键兼容断言）、触发器、部分唯一索引、CompatRow、
异常映射、Connection 包装（rowcount 归一 + DDL 幂等容忍）、真实 SQLite
建库 + 假 MySQL 复制 + 校验 + 回滚全链路。

运行（轻量 harness，不需要 fastapi/cryptography）：
  cd server && python -m pytest tests/test_mysql_dialect.py -q --noconftest
仓库内全量套件里同样可跑（conftest 的依赖齐全时）。
注意：本文件只测翻译与 SQLite 侧；真实 MySQL 需在宝塔机上跑
（见 docs/design/mysql-migration-2026-11-30.md 的“未验证”清单）。
"""
from __future__ import annotations

import importlib.util
import os
import re
import sqlite3
import sys
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

import sqlglot  # noqa: E402
from app import sqlcompat  # noqa: E402
from app.db import connect as app_connect  # noqa: E402
from app.multitenant.db import MIGRATIONS, Connection, Database  # noqa: E402

# ---------------------------------------------------------------------------
# 工具：加载 scripts/ 下的两个脚本（不是包，用文件路径导入）
# ---------------------------------------------------------------------------

def _load_script(name: str):
    path = ROOT / "scripts" / f"{name}.py"
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


migrate_script = _load_script("migrate")
migrate_mysql = _load_script("migrate_mysql")

# ---------------------------------------------------------------------------
# 真实语句数据（从 muse-bridge 头 e6b8157d 的源码里原样摘出，空白已归一）
# ---------------------------------------------------------------------------

REAL_UPSERTS = [
    # (原始 SQLite 语句, 期望的 MySQL 翻译)
    # 「DO NOTHING」翻译出的 `ON DUPLICATE KEY UPDATE col=col` 一律带目标表名限定：
    # 生产 MySQL 8.0.46 实测未限定写法在 SELECT 源含同名列时报 ERROR 1052
    # （Column 'legacy_key' in field list is ambiguous），限定后同一语句正常执行。
    (
        "INSERT INTO mt_quota_balances (org_id,unit,period_start_ms,period_end_ms,granted,consumed,soft_limit,hard_limit,overage_policy,updated_at_ms) VALUES(?,?,?,?,0,0,?,?,?,?) ON CONFLICT DO NOTHING",
        "INSERT IGNORE INTO mt_quota_balances (org_id,unit,period_start_ms,period_end_ms,granted,consumed,soft_limit,hard_limit,overage_policy,updated_at_ms) VALUES(?,?,?,?,0,0,?,?,?,?)",
    ),
    (
        "INSERT INTO mt_quota_ledger (id,org_id,unit,period_start_ms,reason,source_type,source_id, granted_delta,consumed_delta,delta,created_at_ms) VALUES(?,?,?,?, 'grant','period',?,?,0,?,?) ON CONFLICT DO NOTHING",
        "INSERT IGNORE INTO mt_quota_ledger (id,org_id,unit,period_start_ms,reason,source_type,source_id, granted_delta,consumed_delta,delta,created_at_ms) VALUES(?,?,?,?, 'grant','period',?,?,0,?,?)",
    ),
    (
        "INSERT INTO mt_metering_ledger (id,org_id,unit,period_start_ms,state,traffic_class,source_id, usage_amount,saved_amount,host_known_model_tool_rounds,created_at_ms) VALUES(?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT DO NOTHING",
        "INSERT IGNORE INTO mt_metering_ledger (id,org_id,unit,period_start_ms,state,traffic_class,source_id, usage_amount,saved_amount,host_known_model_tool_rounds,created_at_ms) VALUES(?,?,?,?,?,?,?,?,?,?,?)",
    ),
    (
        "INSERT INTO mt_star_ledger (id,org_id,delta,kind,reason,source_id,actor_type,actor_id,created_at_ms) VALUES(?,?,?,?,?,?,?,?,?) ON CONFLICT(org_id,kind,source_id) DO NOTHING",
        "INSERT INTO mt_star_ledger (id,org_id,delta,kind,reason,source_id,actor_type,actor_id,created_at_ms) VALUES(?,?,?,?,?,?,?,?,?) AS new ON DUPLICATE KEY UPDATE org_id=mt_star_ledger.org_id",
    ),
    (
        "INSERT INTO mt_star_balances(org_id,balance,updated_at_ms) VALUES(?,0,?) ON CONFLICT(org_id) DO NOTHING",
        "INSERT INTO mt_star_balances(org_id,balance,updated_at_ms) VALUES(?,0,?) AS new ON DUPLICATE KEY UPDATE org_id=mt_star_balances.org_id",
    ),
    (
        "INSERT INTO mt_checkins(id,org_id,user_id,checkin_date,points,created_at_ms) VALUES(?,?,?,?,1,?) ON CONFLICT(org_id,user_id,checkin_date) DO NOTHING",
        "INSERT INTO mt_checkins(id,org_id,user_id,checkin_date,points,created_at_ms) VALUES(?,?,?,?,1,?) AS new ON DUPLICATE KEY UPDATE org_id=mt_checkins.org_id",
    ),
    (
        "INSERT INTO mt_resource_shares(resource_id,org_id,created_at_ms) VALUES(?,?,?) ON CONFLICT DO NOTHING",
        "INSERT IGNORE INTO mt_resource_shares(resource_id,org_id,created_at_ms) VALUES(?,?,?)",
    ),
    (
        "INSERT INTO mt_entitlements (id,org_id,plan_code,plan_version,source_order_id,status,starts_at_ms,ends_at_ms,revoked_at_ms,created_at_ms) VALUES(?,?,?,?,?,'active',?,NULL,NULL,?) ON CONFLICT(source_order_id) DO NOTHING",
        "INSERT INTO mt_entitlements (id,org_id,plan_code,plan_version,source_order_id,status,starts_at_ms,ends_at_ms,revoked_at_ms,created_at_ms) VALUES(?,?,?,?,?,'active',?,NULL,NULL,?) AS new ON DUPLICATE KEY UPDATE source_order_id=mt_entitlements.source_order_id",
    ),
    (
        "INSERT INTO mt_feature_catalog(key,name,category,description,default_enabled,created_at_ms) VALUES(?,?,?,?,?,?) ON CONFLICT(key) DO NOTHING",
        "INSERT INTO mt_feature_catalog(`key`,name,category,description,default_enabled,created_at_ms) VALUES(?,?,?,?,?,?) AS new ON DUPLICATE KEY UPDATE `key`=mt_feature_catalog.`key`",
    ),
    (
        "INSERT INTO license_tiers (id,name,price_cents,currency,scope,features_json,feature_keys_json,feature_denied_json,note, min_members,max_members,sort_order) VALUES(?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(id) DO NOTHING",
        "INSERT INTO license_tiers (id,name,price_cents,currency,scope,features_json,feature_keys_json,feature_denied_json,note, min_members,max_members,sort_order) VALUES(?,?,?,?,?,?,?,?,?,?,?,?) AS new ON DUPLICATE KEY UPDATE id=license_tiers.id",
    ),
    (
        "INSERT INTO mt_plans (code,version,name,price_minor,currency,token_quota,edg_quota,quota_period, token_soft_limit,token_hard_limit,edg_soft_limit,edg_hard_limit, token_overage_policy,edg_overage_policy,active,updated_at_ms,tier_id) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(code) DO NOTHING",
        "INSERT INTO mt_plans (code,version,name,price_minor,currency,token_quota,edg_quota,quota_period, token_soft_limit,token_hard_limit,edg_soft_limit,edg_hard_limit, token_overage_policy,edg_overage_policy,active,updated_at_ms,tier_id) VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) AS new ON DUPLICATE KEY UPDATE code=mt_plans.code",
    ),
    (
        "INSERT INTO buyer_identity (id,email,mt_user_id,mt_org_id,license_user_id,created_at_ms,updated_at_ms) VALUES(?,?,?,?,?,?,?) ON CONFLICT(email) DO UPDATE SET mt_user_id=COALESCE(buyer_identity.mt_user_id, excluded.mt_user_id), mt_org_id=COALESCE(buyer_identity.mt_org_id, excluded.mt_org_id), license_user_id=COALESCE(buyer_identity.license_user_id, excluded.license_user_id), updated_at_ms=excluded.updated_at_ms",
        "INSERT INTO buyer_identity (id,email,mt_user_id,mt_org_id,license_user_id,created_at_ms,updated_at_ms) VALUES(?,?,?,?,?,?,?) AS new ON DUPLICATE KEY UPDATE mt_user_id=COALESCE(mt_user_id, new.mt_user_id), mt_org_id=COALESCE(mt_org_id, new.mt_org_id), license_user_id=COALESCE(license_user_id, new.license_user_id), updated_at_ms=new.updated_at_ms",
    ),
    (
        "INSERT INTO admin_users (id, username, password_hash, admin_role, created_at) VALUES ('owner', ?, ?, 'owner', ?) ON CONFLICT(id) DO UPDATE SET username=excluded.username, password_hash=excluded.password_hash, admin_role='owner', disabled_at=NULL",
        "INSERT INTO admin_users (id, username, password_hash, admin_role, created_at) VALUES ('owner', ?, ?, 'owner', ?) AS new ON DUPLICATE KEY UPDATE username=new.username, password_hash=new.password_hash, admin_role='owner', disabled_at=NULL",
    ),
    (
        "INSERT INTO mt_login_rate_limits(key_hash,failure_count,first_failed_at_ms,locked_until_ms) VALUES(?,1,?,0) ON CONFLICT(key_hash) DO UPDATE SET failure_count=1,first_failed_at_ms=?,locked_until_ms=0",
        "INSERT INTO mt_login_rate_limits(key_hash,failure_count,first_failed_at_ms,locked_until_ms) VALUES(?,1,?,0) AS new ON DUPLICATE KEY UPDATE failure_count=1, first_failed_at_ms=?, locked_until_ms=0",
    ),
    (
        "INSERT INTO mt_email_templates(kind,subject,body,updated_at_ms) VALUES(?,?,?,?) ON CONFLICT(kind) DO UPDATE SET subject=excluded.subject,body=excluded.body,updated_at_ms=excluded.updated_at_ms",
        "INSERT INTO mt_email_templates(kind,subject,body,updated_at_ms) VALUES(?,?,?,?) AS new ON DUPLICATE KEY UPDATE subject=new.subject, body=new.body, updated_at_ms=new.updated_at_ms",
    ),
    (
        "INSERT INTO license_tier_revocations (tier_id, revoked_at) VALUES (?, ?) ON CONFLICT(tier_id) DO UPDATE SET revoked_at=excluded.revoked_at",
        "INSERT INTO license_tier_revocations (tier_id, revoked_at) VALUES (?, ?) AS new ON DUPLICATE KEY UPDATE revoked_at=new.revoked_at",
    ),
    (
        "INSERT INTO mt_memberships(org_id,user_id,role,created_at_ms) VALUES(?,?,?,?) ON CONFLICT(org_id,user_id) DO UPDATE SET role=excluded.role",
        "INSERT INTO mt_memberships(org_id,user_id,role,created_at_ms) VALUES(?,?,?,?) AS new ON DUPLICATE KEY UPDATE role=new.role",
    ),
    (
        "INSERT INTO mt_campaigns (id,starts_at_ms,ends_at_ms,percent_off,priority,active,updated_at_ms) VALUES(?,?,?,?,?,?,?) ON CONFLICT(id) DO UPDATE SET starts_at_ms=excluded.starts_at_ms, ends_at_ms=excluded.ends_at_ms,percent_off=excluded.percent_off, priority=excluded.priority,active=excluded.active,updated_at_ms=excluded.updated_at_ms",
        "INSERT INTO mt_campaigns (id,starts_at_ms,ends_at_ms,percent_off,priority,active,updated_at_ms) VALUES(?,?,?,?,?,?,?) AS new ON DUPLICATE KEY UPDATE starts_at_ms=new.starts_at_ms, ends_at_ms=new.ends_at_ms, percent_off=new.percent_off, priority=new.priority, active=new.active, updated_at_ms=new.updated_at_ms",
    ),
    (
        "INSERT INTO eco_settings(key, value_json, updated_at) VALUES('economy', ?, ?) ON CONFLICT(key) DO UPDATE SET value_json=excluded.value_json, updated_at=excluded.updated_at",
        "INSERT INTO eco_settings(`key`, value_json, updated_at) VALUES('economy', ?, ?) AS new ON DUPLICATE KEY UPDATE value_json=new.value_json, updated_at=new.updated_at",
    ),
]

# sqlglot 解析不了、但属于合法 MySQL 的语句形态（逐条有原因，见设计文档）。
# 初始为空；harness 跑通后若有新增，必须在这里写清原因，不得悄悄放宽。
KNOWN_SQLGLOT_LIMITS: dict[str, str] = {}


def parse_mysql_or_known(sql: str) -> None:
    """断言一条翻译后的语句能被 sqlglot 按 MySQL 解析，或属于已知限制。"""
    for prefix, reason in KNOWN_SQLGLOT_LIMITS.items():
        if sql.startswith(prefix):
            pytest.xfail(f"sqlglot 限制（已知）: {reason}")
    sqlglot.parse_one(sql, read="mysql")


# ---------------------------------------------------------------------------
# URL 解析
# ---------------------------------------------------------------------------

class TestParseDatabaseUrl:
    def test_sqlite(self):
        parsed = sqlcompat.parse_database_url("sqlite:////opt/marguerite/server/data/site.db")
        assert parsed == {"dialect": "sqlite", "path": "/opt/marguerite/server/data/site.db"}

    def test_mysql_full(self):
        parsed = sqlcompat.parse_database_url("mysql://marguerite:s3cret@127.0.0.1:3306/marguerite")
        assert parsed["dialect"] == "mysql"
        assert parsed["host"] == "127.0.0.1"
        assert parsed["port"] == 3306
        assert parsed["user"] == "marguerite"
        assert parsed["password"] == "s3cret"
        assert parsed["database"] == "marguerite"
        assert parsed["charset"] == "utf8mb4"

    def test_mysql_defaults(self):
        parsed = sqlcompat.parse_database_url("mysql://user@db.internal/marguerite")
        assert parsed["port"] == 3306
        assert parsed["password"] == ""
        assert parsed["charset"] == "utf8mb4"

    def test_mysql_password_url_encoded(self):
        parsed = sqlcompat.parse_database_url("mysql://user:p%40ss%3Aw%2Frd@127.0.0.1/marguerite")
        assert parsed["password"] == "p@ss:w/rd"

    def test_postgres_kept(self):
        assert sqlcompat.parse_database_url("postgresql://u:p@h/db")["dialect"] == "postgres"

    def test_postgres_introspection_follows_search_path(self):
        tables = sqlcompat.table_names_query("postgres")
        columns = sqlcompat.table_columns_query("postgres", "mt_users")
        assert "current_schemas(false)" in tables
        assert "table_schema = 'public'" not in tables
        assert "current_schemas(false)" in columns
        assert "table_schema = ANY(current_schemas(false))" in columns

    @pytest.mark.parametrize("bad", ["", "mysql://", "mysql://user@host", "sqlite://relative.db", "oracle://u:p@h/db"])
    def test_rejects_unknown(self, bad):
        with pytest.raises(ValueError):
            sqlcompat.parse_database_url(bad)


# ---------------------------------------------------------------------------
# 占位符
# ---------------------------------------------------------------------------

class TestReplacePlaceholders:
    def test_simple(self):
        assert sqlcompat.replace_placeholders("SELECT * FROM t WHERE a=? AND b=?") == \
            "SELECT * FROM t WHERE a=%s AND b=%s"

    def test_question_mark_in_literal_untouched(self):
        assert sqlcompat.replace_placeholders("SELECT 'is this?' WHERE a=?") == \
            "SELECT 'is this?' WHERE a=%s"

    def test_escaped_quote(self):
        assert sqlcompat.replace_placeholders("SELECT 'it''s ?' WHERE a=?") == \
            "SELECT 'it''s ?' WHERE a=%s"


# ---------------------------------------------------------------------------
# upsert 翻译：21 条真实语句逐条断言 + 006 的 INSERT...SELECT 形态
# ---------------------------------------------------------------------------

class TestUpsertTranslation:
    @pytest.mark.parametrize("sqlite_sql,expected", REAL_UPSERTS, ids=[f"case-{i}" for i in range(len(REAL_UPSERTS))])
    def test_real_statements(self, sqlite_sql, expected):
        translated = sqlcompat.translate_sql(sqlite_sql, "mysql")
        assert len(translated) == 1
        assert translated[0] == expected
        parse_mysql_or_known(translated[0])

    def test_insert_select_on_conflict_from_006(self):
        sqlite_sql = (
            "INSERT INTO mt_feature_catalog (key,name,category,description,default_enabled,created_at_ms) "
            "SELECT 'x','X','c','d',1,123 ON CONFLICT(legacy_key) DO NOTHING"
        )
        translated = sqlcompat.translate_sql(sqlite_sql, "mysql")
        assert translated == [
            "INSERT INTO mt_feature_catalog (`key`,name,category,description,default_enabled,created_at_ms) "
            "SELECT 'x','X','c','d',1,123 AS new ON DUPLICATE KEY UPDATE legacy_key=mt_feature_catalog.legacy_key"
        ]
        parse_mysql_or_known(translated[0])

    def test_unknown_upsert_form_fails_closed(self):
        with pytest.raises(ValueError):
            sqlcompat.translate_sql(
                "INSERT INTO t VALUES(1) ON CONFLICT(a) DO UPDATE SET b=1 WHERE b>0", "mysql")
        with pytest.raises(ValueError):
            sqlcompat.translate_sql(
                "INSERT INTO t VALUES(1) RETURNING id", "mysql")

    def test_insert_or_ignore_and_replace(self):
        assert sqlcompat.translate_sql("INSERT OR IGNORE INTO t(a) VALUES(?)", "mysql") == \
            ["INSERT IGNORE INTO t(a) VALUES(?)"]
        assert sqlcompat.translate_sql("INSERT OR REPLACE INTO t(a) VALUES(?)", "mysql") == \
            ["REPLACE INTO t(a) VALUES(?)"]

    def test_collate_nocase_stripped(self):
        assert sqlcompat.translate_sql("SELECT * FROM t WHERE email=? COLLATE NOCASE", "mysql") == \
            ["SELECT * FROM t WHERE email=?"]


# ---------------------------------------------------------------------------
# DDL 翻译：全部已签入的迁移文件 + schema.sql + seed.sql
# ---------------------------------------------------------------------------

def all_sql_files() -> list[Path]:
    files = [ROOT / "db" / "schema.sql", ROOT / "db" / "seed.sql"]
    for pattern in ("app/multitenant/migrations/*.sql", "app/billing/migrations/*.sql",
                    "app/gateway/migrations/*.sql", "app/commerce/migrations/*.sql",
                    "app/ecosystem/migrations/*.sql", "app/marketplace/migrations/*.sql"):
        files.extend(sorted(ROOT.glob(pattern)))
    return files


SQLITE_ISMS = [
    (r"\bPRAGMA\b", "PRAGMA"),
    (r"\bAUTOINCREMENT\b", "AUTOINCREMENT"),
    (r"\bCOLLATE\s+NOCASE\b", "COLLATE NOCASE"),
    (r"\bOR\s+IGNORE\b", "OR IGNORE"),
    (r"\bINSERT\s+OR\s+REPLACE\b", "INSERT OR REPLACE"),
    (r"\bON\s+CONFLICT\b", "ON CONFLICT"),
    (r"CREATE\s+(UNIQUE\s+)?INDEX\s+IF\s+NOT\s+EXISTS", "INDEX IF NOT EXISTS"),
    (r"CREATE\s+VIEW\s+IF\s+NOT\s+EXISTS", "VIEW IF NOT EXISTS"),
    (r"CREATE\s+TRIGGER\s+IF\s+NOT\s+EXISTS", "TRIGGER IF NOT EXISTS"),
    (r"\bTEXT\s+PRIMARY\s+KEY\b", "TEXT PRIMARY KEY"),
    (r"\bsqlite_master\b", "sqlite_master"),
    (r"\browid\b", "rowid"),
    (r"\bRAISE\s*\(", "RAISE("),
    (r"\bWITHOUT\s+ROWID\b", "WITHOUT ROWID"),
    (r"\bRETURNING\b", "RETURNING"),
]


def translated_statements() -> list[tuple[Path, str, str]]:
    """全部迁移文件的每条语句翻译后（返回 (文件, 原语句, 翻译后语句)）。"""
    out = []
    for path in all_sql_files():
        assert path.exists(), f"迁移文件缺失: {path}"
        for statement in sqlcompat.split_statements(path.read_text(encoding="utf-8")):
            for translated in sqlcompat.translate_sql(statement, "mysql"):
                out.append((path, statement, translated))
    return out


class TestDDLTranslation:
    def test_all_files_present(self):
        files = all_sql_files()
        assert len(files) >= 13, f"迁移文件太少（{len(files)}），harness 树可能不完整"

    def test_no_sqlite_idioms_remain(self):
        bad = []
        for path, original, translated in translated_statements():
            for pattern, name in SQLITE_ISMS:
                if re.search(pattern, translated, re.IGNORECASE):
                    bad.append(f"{path.name}: {name} in {translated[:120]!r}")
        assert not bad, "翻译后仍残留 SQLite 写法:\n" + "\n".join(bad[:10])

    def test_all_translated_statements_parse_as_mysql(self):
        for path, original, translated in translated_statements():
            parse_mysql_or_known(translated)

    def test_market_order_token_and_payment_defaults_are_not_text(self):
        paths = [
            ROOT / "app" / "marketplace" / "migrations" / "001_marketplace.sql",
            ROOT / "app" / "marketplace" / "migrations" / "002_buyer_identity_payment.sql",
            ROOT / "app" / "marketplace" / "service.py",
            ROOT / "app" / "marketplace" / "db.py",
        ]
        offenders = []
        for path in paths:
            in_scope = path.suffix == ".py"
            for number, line in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
                if path.suffix == ".sql":
                    if re.match(r"CREATE TABLE IF NOT EXISTS (market_orders|market_buyer_tokens)\b", line):
                        in_scope = True
                    elif re.match(r"CREATE TABLE IF NOT EXISTS \w+", line):
                        in_scope = "market_payment_events" in line or "market_settings_events" in line
                    elif in_scope and line.strip().startswith(");"):
                        in_scope = False
                    if line.startswith("ALTER TABLE market_buyer_tokens"):
                        in_scope = True
                if in_scope and re.search(r"\bTEXT\s+NOT\s+NULL\s+DEFAULT\b", line, re.IGNORECASE):
                    offenders.append(f"{path.relative_to(ROOT)}:{number}: {line.strip()}")
        assert offenders == [], "MySQL 8 不允许 TEXT 列非空默认值:\n" + "\n".join(offenders)
        assert "VARCHAR(191) NOT NULL DEFAULT ''" in paths[1].read_text(encoding="utf-8")

    def test_key_byte_lengths(self):
        """每张表、每个主键/唯一键的字节长 ≤ 3072（utf8mb4 每字符 4 字节）。"""
        worst: list[tuple[str, str, int]] = []
        for path, original, translated in translated_statements():
            if not re.match(r"CREATE\s+TABLE", translated, re.IGNORECASE):
                continue
            table, columns, keys = _parse_create_table(translated)
            for key_name, key_cols in keys:
                total = 0
                for col in key_cols:
                    col_type = columns[col]
                    match = re.fullmatch(r"VARCHAR\((\d+)\)", col_type)
                    if match:
                        total += int(match.group(1)) * 4
                    elif col_type in ("BIGINT", "INTEGER"):
                        total += 8
                    else:
                        raise AssertionError(f"{table} 键列 {col} 是 {col_type}（TEXT 不能进键）")
                worst.append((table, key_name, total))
                assert total <= sqlcompat.MYSQL_MAX_KEY_BYTES, \
                    f"{table} 的 {key_name} 键长 {total} 字节，超过 MySQL 上限 3072"
        assert worst, "没有解析到任何主键/唯一键，测试本身可能失效"
        worst.sort(key=lambda item: -item[2])
        assert worst[0][2] <= sqlcompat.MYSQL_MAX_KEY_BYTES
        # 审计已知的最坏情况：mt_quota_ledger 复合唯一键 2820 字节。
        assert any(t == "mt_quota_ledger" and n == 2820 for t, _, n in worst), \
            f"未找到预期的最坏键（mt_quota_ledger 2820 字节），实际最坏: {worst[:3]}"

    def test_foreign_key_type_compatibility(self):
        """外键列与被引主键列的类型/长度必须一致（否则 MySQL 报 3780）。"""
        tables: dict[str, dict[str, str]] = {}
        references: list[tuple[str, str, str, str]] = []
        for path, original, translated in translated_statements():
            if not re.match(r"CREATE\s+TABLE", translated, re.IGNORECASE):
                continue
            table, columns, _keys = _parse_create_table(translated)
            tables[table] = columns
            for raw in sqlcompat.split_statements(path.read_text(encoding="utf-8")):
                pass
            for match in re.finditer(
                    r"`?([A-Za-z_][\w]*)`?\s+(?:VARCHAR\(\d+\)|TEXT|BIGINT|INTEGER)[^,]*?"
                    r"REFERENCES\s+([A-Za-z_][\w]*)\(([A-Za-z_][\w]*)\)",
                    translated, re.IGNORECASE):
                references.append((table, match.group(1), match.group(2), match.group(3)))
        assert references, "没有解析到任何外键，测试本身可能失效"
        problems = []
        for table, column, ref_table, ref_column in references:
            if ref_table not in tables:
                problems.append(f"{table}.{column} 引用了未建表的 {ref_table}({ref_column})")
                continue
            if ref_column not in tables[ref_table]:
                problems.append(f"{table}.{column} 引用了 {ref_table} 里不存在的列 {ref_column}")
                continue
            got = tables[table][column]
            want = tables[ref_table][ref_column]
            if got != want:
                problems.append(f"{table}.{column} 是 {got}，被引 {ref_table}.{ref_column} 是 {want}")
        assert not problems, "外键类型不一致:\n" + "\n".join(problems[:10])


def _parse_create_table(sql: str) -> tuple[str, dict[str, str], list[tuple[str, list[str]]]]:
    """解析一条翻译后的 CREATE TABLE：返回 (表名, {列: 类型}, [(键名, [列])]）。"""
    match = re.match(
        r"CREATE\s+TABLE\s+IF\s+NOT\s+EXISTS\s+([A-Za-z_][\w]*)\s*\((.*)\)\s*ENGINE=",
        sql, re.IGNORECASE | re.DOTALL)
    assert match, f"无法解析 CREATE TABLE: {sql[:120]!r}"
    table = match.group(1)
    body = match.group(2)
    columns: dict[str, str] = {}
    keys: list[tuple[str, list[str]]] = []
    for item in sqlcompat._split_top_level_commas(body):
        item = item.strip()
        upper = item.upper()
        if upper.startswith("PRIMARY KEY"):
            cols = re.search(r"\(([^)]*)\)", item).group(1)
            keys.append(("PRIMARY KEY", [c.strip() for c in cols.split(",")]))
        elif upper.startswith("UNIQUE"):
            cols = re.search(r"\(([^)]*)\)", item).group(1)
            keys.append(("UNIQUE", [c.strip() for c in cols.split(",")]))
        elif upper.startswith(("CHECK", "FOREIGN KEY", "CONSTRAINT")):
            continue
        else:
            col_match = re.match(r"`?([A-Za-z_][\w]*)`?\s+(VARCHAR\(\d+\)|TEXT|BIGINT|INTEGER|REAL|BLOB)", item, re.IGNORECASE)
            assert col_match, f"无法解析列定义: {item!r}"
            columns[col_match.group(1)] = col_match.group(2).upper()
            if re.search(r"\bPRIMARY\s+KEY\b", item, re.IGNORECASE):
                keys.append((f"PK({col_match.group(1)})", [col_match.group(1)]))
            elif re.search(r"\bUNIQUE\b", item, re.IGNORECASE):
                keys.append((f"UNIQUE({col_match.group(1)})", [col_match.group(1)]))
    return table, columns, keys


# ---------------------------------------------------------------------------
# 触发器 / 部分唯一索引 / 视图 / ALTER
# ---------------------------------------------------------------------------

class TestTriggerAndIndexTranslation:
    def test_append_only_trigger(self):
        sqlite_sql = (
            "CREATE TRIGGER IF NOT EXISTS mt_orders_no_update BEFORE UPDATE ON mt_orders "
            "BEGIN SELECT RAISE(ABORT, 'mt_orders is append-only'); END;"
        )
        translated = sqlcompat.translate_sql(sqlite_sql, "mysql")
        assert translated == [
            "DROP TRIGGER IF EXISTS mt_orders_no_update",
            "CREATE TRIGGER mt_orders_no_update BEFORE UPDATE ON mt_orders FOR EACH ROW "
            "BEGIN SIGNAL SQLSTATE '45000' SET MESSAGE_TEXT = 'mt_orders is append-only'; END",
        ]
        for statement in translated:
            parse_mysql_or_known(statement)

    def test_unknown_trigger_form_fails_closed(self):
        with pytest.raises(ValueError):
            sqlcompat.translate_sql(
                "CREATE TRIGGER t AFTER INSERT ON x BEGIN SELECT 1; END;", "mysql")

    def test_partial_index_is_not_null(self):
        translated = sqlcompat.translate_sql(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_license_users_mt_user "
            "ON license_users(mt_user_id) WHERE mt_user_id IS NOT NULL", "mysql")
        assert translated == ["CREATE UNIQUE INDEX idx_license_users_mt_user ON license_users(mt_user_id)"]
        parse_mysql_or_known(translated[0])

    def test_partial_index_not_empty(self):
        translated = sqlcompat.translate_sql(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_eco_reviews_order_user "
            "ON eco_reviews (order_id, user_id) WHERE order_id<>''", "mysql")
        assert translated == [
            "ALTER TABLE eco_reviews ADD COLUMN __uq_idx_eco_reviews_order_user VARCHAR(191) "
            "GENERATED ALWAYS AS (NULLIF(order_id, '')) STORED",
            "CREATE UNIQUE INDEX idx_eco_reviews_order_user ON eco_reviews(__uq_idx_eco_reviews_order_user, user_id)",
        ]
        for statement in translated:
            parse_mysql_or_known(statement)

    def test_partial_index_equals_literal(self):
        translated = sqlcompat.translate_sql(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_mt_accounts_platform "
            "ON mt_accounts(code) WHERE owner_type='platform'", "mysql")
        assert translated == [
            "ALTER TABLE mt_accounts ADD COLUMN __uq_idx_mt_accounts_platform VARCHAR(191) "
            "GENERATED ALWAYS AS (IF(owner_type='platform', code, NULL)) STORED",
            "CREATE UNIQUE INDEX idx_mt_accounts_platform ON mt_accounts(__uq_idx_mt_accounts_platform)",
        ]
        for statement in translated:
            parse_mysql_or_known(statement)

    def test_partial_index_equals_literal_multi_column(self):
        translated = sqlcompat.translate_sql(
            "CREATE UNIQUE INDEX IF NOT EXISTS idx_mt_accounts_org "
            "ON mt_accounts(org_id, currency) WHERE owner_type='org'", "mysql")
        assert translated == [
            "ALTER TABLE mt_accounts ADD COLUMN __uq_idx_mt_accounts_org VARCHAR(512) "
            "GENERATED ALWAYS AS (IF(owner_type='org', CONCAT(org_id, CHAR(31), currency), NULL)) STORED",
            "CREATE UNIQUE INDEX idx_mt_accounts_org ON mt_accounts(__uq_idx_mt_accounts_org)",
        ]
        for statement in translated:
            parse_mysql_or_known(statement)

    def test_create_view_and_alter(self):
        assert sqlcompat.translate_sql(
            "CREATE VIEW IF NOT EXISTS v AS SELECT 1 AS a", "mysql") == \
            ["CREATE OR REPLACE VIEW v AS SELECT 1 AS a"]
        assert sqlcompat.translate_sql(
            "ALTER TABLE mt_orders ADD COLUMN IF NOT EXISTS coupon_code TEXT", "mysql") == \
            ["ALTER TABLE mt_orders ADD COLUMN coupon_code TEXT"]

    def test_pragma_and_sqlite_master_translation(self):
        translated = sqlcompat.translate_sql("PRAGMA table_info(mt_orders)", "mysql")
        assert len(translated) == 1
        assert "INFORMATION_SCHEMA.COLUMNS" in translated[0]
        assert "TABLE_NAME = 'mt_orders'" in translated[0]
        assert sqlcompat.translate_sql("PRAGMA foreign_keys", "mysql") == \
            ["SELECT @@foreign_key_checks AS foreign_keys"]
        with pytest.raises(ValueError):
            sqlcompat.translate_sql("PRAGMA foreign_key_check", "mysql")
        translated = sqlcompat.translate_sql(
            "SELECT name FROM sqlite_master WHERE type='table'", "mysql")
        assert "INFORMATION_SCHEMA.TABLES" in translated[0]
        translated = sqlcompat.translate_sql(
            "SELECT name FROM sqlite_master WHERE type='table' AND name LIKE 'eco_%'", "mysql")
        assert "TABLE_NAME LIKE 'eco\\_%'" in translated[0]

    def test_split_statements_keeps_trigger_body(self):
        text = (
            "CREATE TABLE t (a TEXT);\n"
            "CREATE TRIGGER IF NOT EXISTS t_no_update BEFORE UPDATE ON t "
            "BEGIN SELECT RAISE(ABORT, 't is append-only'); END;\n"
            "CREATE INDEX i ON t(a);\n"
        )
        statements = sqlcompat.split_statements(text)
        assert len(statements) == 3
        assert statements[1].startswith("CREATE TRIGGER")


# ---------------------------------------------------------------------------
# CompatRow / 异常映射
# ---------------------------------------------------------------------------

class TestCompatRow:
    def test_both_access_styles(self):
        row = sqlcompat.CompatRow((1, "a"), ["id", "name"])
        assert row[0] == 1
        assert row["id"] == 1
        assert row["name"] == "a"
        assert row[1] == "a"
        assert dict(row) == {"id": 1, "name": "a"}
        assert row.keys() == ["id", "name"]
        assert "name" in row
        assert "nope" not in row
        assert row.get("name") == "a"
        assert row.get("nope") is None
        assert tuple(row) == (1, "a")

    def test_missing_key_raises(self):
        row = sqlcompat.CompatRow((1,), ["id"])
        with pytest.raises(KeyError):
            _ = row["nope"]


class FakePymysqlError(Exception):
    pass


class TestTranslateError:
    def test_duplicate_key(self):
        exc = sqlcompat.translate_error(FakePymysqlError(1062, "Duplicate entry 'x' for key 't.PRIMARY'"))
        assert isinstance(exc, sqlite3.IntegrityError)
        assert "UNIQUE constraint failed" in str(exc)

    def test_no_such_table_keeps_phrase(self):
        exc = sqlcompat.translate_error(FakePymysqlError(1146, "Table 'marguerite.nope' doesn't exist"))
        assert isinstance(exc, sqlite3.OperationalError)
        # buyer_identity._safe_fetchone 按 "no such table" 判断，必须保留。
        assert "no such table" in str(exc)

    def test_lock_errors(self):
        for code in (1205, 1213):
            exc = sqlcompat.translate_error(FakePymysqlError(code, "Lock wait timeout"))
            assert isinstance(exc, sqlite3.OperationalError)
            assert "database is locked" in str(exc)

    def test_other_errors_are_operational(self):
        exc = sqlcompat.translate_error(FakePymysqlError(2003, "Can't connect to MySQL server"))
        assert isinstance(exc, sqlite3.OperationalError)

    def test_non_pymysql_passes_through(self):
        original = ValueError("boom")
        assert sqlcompat.translate_error(original) is original


# ---------------------------------------------------------------------------
# Connection 包装（假 PyMySQL 原始连接）
# ---------------------------------------------------------------------------

class FakeRawCursor:
    def __init__(self, raw):
        self.raw = raw
        self.rowcount = 1
        self._rows = []
        self.description = None

    def execute(self, sql, params=()):
        self.raw.executed.append((sql, params))
        behavior = self.raw.behavior
        for prefix, (rowcount, rows, error, description) in behavior.items():
            if sql.startswith(prefix):
                if error is not None:
                    raise error
                self.rowcount = rowcount
                self._rows = rows
                self.description = description
                return self
        self.rowcount = 1
        self._rows = []
        self.description = None
        return self

    def fetchone(self):
        return self._rows[0] if self._rows else None

    def fetchall(self):
        return list(self._rows)

    def fetchmany(self, size=None):
        return list(self._rows[:size]) if size is not None else list(self._rows)

    def close(self):
        pass


class FakeRaw:
    def __init__(self):
        self.executed: list[tuple[str, tuple]] = []
        self.behavior: dict[str, tuple] = {}
        self.committed = 0
        self.rolled_back = 0
        self.closed = False

    def cursor(self):
        return FakeRawCursor(self)

    def commit(self):
        self.committed += 1

    def rollback(self):
        self.rolled_back += 1

    def close(self):
        self.closed = True


def fake_connection(behavior=None):
    raw = FakeRaw()
    raw.behavior = behavior or {}
    return Connection(raw, "mysql"), raw


class TestConnectionWrapper:
    def test_upsert_rowcount_normalized(self):
        for raw_count, expected in ((0, 1), (1, 1), (2, 1)):
            connection, raw = fake_connection({
                "INSERT INTO t": (raw_count, [], None, None),
            })
            cursor = connection.execute(
                "INSERT INTO t(a) VALUES(?) ON CONFLICT(a) DO UPDATE SET a=excluded.a", (1,))
            assert cursor.rowcount == expected, f"原始 rowcount {raw_count} 应归一为 {expected}"

    def test_do_nothing_rowcount_kept(self):
        for raw_count, expected in ((0, 0), (1, 1)):
            connection, raw = fake_connection({
                "INSERT IGNORE INTO t": (raw_count, [], None, None),
            })
            cursor = connection.execute("INSERT INTO t(a) VALUES(?) ON CONFLICT DO NOTHING", (1,))
            assert cursor.rowcount == expected

    def test_replace_rowcount_normalized(self):
        connection, raw = fake_connection({"REPLACE INTO t": (2, [], None, None)})
        cursor = connection.execute("INSERT OR REPLACE INTO t(a) VALUES(?)", (1,))
        assert cursor.rowcount == 1

    def test_ddl_idempotent_error_swallowed(self):
        connection, raw = fake_connection({
            "CREATE TABLE": (0, [], FakePymysqlError(1050, "Table 't' already exists"), None),
        })
        cursor = connection.execute("CREATE TABLE IF NOT EXISTS t (id TEXT PRIMARY KEY)")
        assert cursor.fetchone() is None
        assert raw.executed[0][0].startswith("CREATE TABLE IF NOT EXISTS t")

    def test_ddl_other_error_raised_as_sqlite_error(self):
        connection, raw = fake_connection({
            "CREATE TABLE": (0, [], FakePymysqlError(1146, "Table 'x' doesn't exist"), None),
        })
        with pytest.raises(sqlite3.OperationalError) as excinfo:
            connection.execute("CREATE TABLE IF NOT EXISTS t (id TEXT PRIMARY KEY)")
        assert "no such table" in str(excinfo.value)

    def test_begin_translated(self):
        connection, raw = fake_connection()
        connection.execute("BEGIN IMMEDIATE")
        assert raw.executed[0][0] == "START TRANSACTION"

    def test_pragma_table_info_translated_and_row_shaped(self):
        rows = [sqlcompat.CompatRow((0, "id", "TEXT", 0, None, 1), ["cid", "name", "type", "notnull", "dflt_value", "pk"])]
        connection, raw = fake_connection({
            "SELECT 0 AS cid": (1, rows, None, [("cid",), ("name",), ("type",), ("notnull",), ("dflt_value",), ("pk",)]),
        })
        cursor = connection.execute("PRAGMA table_info(mt_orders)")
        fetched = cursor.fetchall()
        assert fetched[0][1] == "id"
        assert fetched[0]["name"] == "id"

    def test_executescript_translates_each_statement(self):
        connection, raw = fake_connection()
        connection.executescript(
            "CREATE TABLE IF NOT EXISTS buyer_identity (\n"
            "    id TEXT PRIMARY KEY,\n"
            "    email TEXT NOT NULL COLLATE NOCASE UNIQUE\n"
            ");\n"
            "CREATE INDEX IF NOT EXISTS idx_buyer_identity_mt_user ON buyer_identity(mt_user_id);\n"
        )
        assert len(raw.executed) == 2
        assert "VARCHAR(320)" in raw.executed[0][0]
        assert "COLLATE NOCASE" not in raw.executed[0][0]
        assert raw.executed[1][0].startswith("CREATE INDEX idx_buyer_identity_mt_user")

    def test_passthrough_dialects(self):
        assert sqlcompat.translate_sql("SELECT 1", "sqlite") == ["SELECT 1"]
        assert sqlcompat.translate_sql("SELECT 1", "postgres") == ["SELECT 1"]


# ---------------------------------------------------------------------------
# 真实 SQLite 建库 + 假 MySQL 复制 + 校验 + 回滚（全链路）
# ---------------------------------------------------------------------------

class FakeMysqlCursor:
    def __init__(self, target, sql, params):
        self.target = target
        self.sql = sql
        self.params = params
        self.rowcount = 0
        self.description = None

    def fetchone(self):
        rows = self.fetchall()
        return rows[0] if rows else None

    def fetchall(self):
        pragma = re.match(
            r"PRAGMA\s+table_info\(\s*([A-Za-z_][\w]*)\s*\)", self.sql, re.IGNORECASE)
        if pragma:
            # 目标库的列清单：真 MySQL 由 sqlcompat 把 PRAGMA 翻译成 information_schema
            # 查询并对齐成 (cid, name, type, notnull, dflt_value, pk) 六列，这里同形返回。
            names = self.target.schema.get(pragma.group(1), [])
            return [(index, name, "TEXT", 0, None, 0) for index, name in enumerate(names)]
        match = re.match(
            r"SELECT\s+(.+?)\s+FROM\s+([A-Za-z_][\w]*)", self.sql, re.IGNORECASE | re.DOTALL)
        if match:
            wanted, table = match.group(1), match.group(2)
            # 列清单以目标库 schema 为准（真库由 PRAGMA/information_schema 给出），
            # 空表没有 INSERT 记录，不能因此判定「无此列」。
            stored_columns, rows = self.target.tables.get(table, ([], []))
            columns = self.target.schema.get(table) or stored_columns
            if wanted.strip() == "*":
                selected = list(columns)
            else:
                # table_checksum 按列名显式取数（不依赖列序），假库必须真的投影，
                # 否则两边校验和必然不符。
                selected = [c.strip() for c in wanted.split(",")]
                unknown = [c for c in selected if c not in columns]
                if unknown:
                    raise sqlite3.OperationalError(f"no such column: {unknown[0]}")
            index = {name: i for i, name in enumerate(columns)}
            projected = [tuple(row[index[c]] for c in selected) for row in rows]
            self.description = [(c,) for c in selected]
            return [sqlcompat.CompatRow(row, selected) for row in projected]
        return []

    def fetchmany(self, size=None):
        rows = self.fetchall()
        return rows[:size] if size is not None else rows

    def close(self):
        pass


class FakeMysqlConnection:
    """内存假 MySQL：INSERT 存行，SELECT * 返回存的行（供复制/校验测试）。"""

    def __init__(self):
        self.tables: dict[str, tuple[list[str], list[tuple]]] = {}
        # 目标库已有的列清单：生产里由 run_schema 建表产生，copy_table 会拿它
        # 核对「源列是否都在目标表里」，缺列必须报错而不是静默错位。
        self.schema: dict[str, list[str]] = {}
        self.statements: list[tuple[str, tuple]] = []
        self.dialect = "mysql"

    def execute(self, sql, params=()):
        self.statements.append((sql, params))
        match = re.match(
            r"INSERT INTO ([A-Za-z_][\w]*) \(([^)]*)\) VALUES", sql, re.IGNORECASE)
        if match:
            table = match.group(1)
            columns = [c.strip() for c in match.group(2).split(",")]
            _, rows = self.tables.get(table, (columns, []))
            rows.append(tuple(params))
            self.tables[table] = (columns, rows)
            cursor = FakeMysqlCursor(self, sql, params)
            cursor.rowcount = 1
            return cursor
        return FakeMysqlCursor(self, sql, params)

    def commit(self):
        pass

    def rollback(self):
        pass

    def close(self):
        pass


def build_real_sqlite_db(tmp_path: Path) -> str:
    """用真实迁移代码在临时 SQLite 库上建库（含多租户层）。"""
    db_path = tmp_path / "site.db"
    url = f"sqlite:///{db_path}"
    old = os.environ.get("MARGUERITE_MULTITENANT_ENABLED")
    os.environ["MARGUERITE_MULTITENANT_ENABLED"] = "true"
    try:
        migrate_script.migrate(url, ROOT / "db" / "schema.sql", ROOT / "db" / "seed.sql")
    finally:
        if old is None:
            os.environ.pop("MARGUERITE_MULTITENANT_ENABLED", None)
        else:
            os.environ["MARGUERITE_MULTITENANT_ENABLED"] = old
    return url


class TestEndToEndWithFakeMysql:
    def test_sqlite_path_unchanged(self, tmp_path):
        url = build_real_sqlite_db(tmp_path)
        connection = sqlite3.connect(url.removeprefix("sqlite:///"))
        connection.row_factory = sqlite3.Row
        tables = {row[0] for row in connection.execute(
            "SELECT name FROM sqlite_master WHERE type='table'").fetchall()}
        assert len(tables) >= 21 + 30, f"表太少（{len(tables)}），迁移可能没跑全"
        # SQLite 路径不经过翻译：仍是 TEXT PRIMARY KEY。
        row = connection.execute(
            "SELECT sql FROM sqlite_master WHERE name='license_users'").fetchone()
        assert "TEXT PRIMARY KEY" in row[0]
        # 种子数据在。
        assert connection.execute("SELECT COUNT(*) FROM license_tiers").fetchone()[0] >= 1
        # 多租户版本门：与 app/multitenant/db.py::MIGRATIONS 的完整集合逐一对账。
        # 注册表含纯 Python 迁移、跨目录迁移及并行批次的同号不同键版本；
        # 未注册的预置 SQL（如 014_payouts.sql）不属于本集合。
        expected_versions = {version for version, _path in MIGRATIONS}
        assert len(expected_versions) == len(MIGRATIONS), "MIGRATIONS 版本键不得重复"
        versions = {row[0] for row in connection.execute(
            "SELECT version FROM mt_schema_migrations").fetchall()}
        assert versions == expected_versions, (
            f"多租户版本门缺失/多余: actual={sorted(versions)} "
            f"expected={sorted(expected_versions)}"
        )
        connection.close()

    def test_copy_verify_and_tamper(self, tmp_path):
        url = build_real_sqlite_db(tmp_path)
        source = migrate_mysql.connect_sqlite(url)
        try:
            tables = migrate_mysql.list_tables(source)
            assert len(tables) >= 50
            fk_map = {table: migrate_mysql.table_foreign_keys(source, table) for table in tables}
            order, had_cycle = migrate_mysql.topo_sort(tables, fk_map)
            assert not had_cycle, "外键拓扑序出现环"
            # 父表必须在子表之前。
            position = {table: i for i, table in enumerate(order)}
            for table, parents in fk_map.items():
                for parent in parents:
                    # 自引用外键（如账目树 parent 指回本表）不构成前后序约束。
                    if parent in position and parent != table:
                        assert position[parent] < position[table], f"{parent} 应在 {table} 之前"
            target = FakeMysqlConnection()
            # 生产链路里 run_schema 已先在目标库建好表；假库不会执行 DDL，
            # 这里按源列清单播种，等价于「目标 schema 已对齐」。
            for table in order:
                target.schema[table] = [c["name"] for c in migrate_mysql.table_columns(source, table)]
            total = 0
            for table in order:
                total += migrate_mysql.copy_table(source, target, table)
            assert total > 0
            assert migrate_mysql.cmd_verify(source, target, tables) == 0
            # 篡改一行 → 校验必须失败。
            some_table = next(t for t in tables if target.tables.get(t, ([], []))[1])
            target.tables[some_table][1].pop()
            assert migrate_mysql.cmd_verify(source, target, tables) == 1
        finally:
            source.close()

    def test_copy_table_rejects_target_missing_columns(self, tmp_path):
        """目标表缺源列时必须大声报错，不能按位置静默错位写入。"""
        url = build_real_sqlite_db(tmp_path)
        source = migrate_mysql.connect_sqlite(url)
        try:
            table = migrate_mysql.list_tables(source)[0]
            columns = [c["name"] for c in migrate_mysql.table_columns(source, table)]
            target = FakeMysqlConnection()
            target.schema[table] = columns[:-1]

            with pytest.raises(RuntimeError) as excinfo:
                migrate_mysql.copy_table(source, target, table)
            assert columns[-1] in str(excinfo.value), str(excinfo.value)
            assert target.tables.get(table, ([], []))[1] == []
        finally:
            source.close()

    def test_snapshot_and_rollback(self, tmp_path):
        url = build_real_sqlite_db(tmp_path)
        snapshot = tmp_path / "pre-mysql.db"
        migrate_mysql.snapshot_sqlite(url, snapshot)
        assert snapshot.exists() and snapshot.stat().st_size > 0
        probe = sqlite3.connect(snapshot)
        tables = [row[0] for row in probe.execute(
            "SELECT name FROM sqlite_master WHERE type='table'").fetchall()]
        probe.close()
        assert len(tables) >= 50
        assert migrate_mysql.cmd_rollback(snapshot, confirm=False, restart=False) == 2
        assert migrate_mysql.cmd_rollback(snapshot, confirm=True, restart=False) == 0
        assert migrate_mysql.cmd_rollback(tmp_path / "nope.db", confirm=True, restart=False) == 1

    def test_app_db_connect_sqlite_wal(self, tmp_path):
        url = build_real_sqlite_db(tmp_path)
        with app_connect(url) as connection:
            mode = connection.execute("PRAGMA journal_mode").fetchone()[0]
            assert mode == "wal"
            assert connection.execute("SELECT COUNT(*) FROM license_tiers").fetchone()[0] >= 1

    def test_gateway_and_storefront_migrate_on_sqlite(self, tmp_path):
        """网关/商城迁移在 SQLite 上跑通（run_schema 里 MySQL 上走同一函数，
        语句翻译由 DDL 扫掠覆盖；两个分支合起来才是全套迁移）。"""
        from app.commerce.db import migrate_storefront
        from app.gateway.db import migrate_gateway

        url = build_real_sqlite_db(tmp_path)
        database = Database(url)
        migrate_gateway(database)
        migrate_storefront(database)
        connection = sqlite3.connect(url.removeprefix("sqlite:///"))
        tables = {row[0] for row in connection.execute(
            "SELECT name FROM sqlite_master WHERE type='table'").fetchall()}
        assert "gw_requests" in tables
        assert "gw_schema_migrations" in tables
        assert "sf_models" in tables
        assert "sf_schema_migrations" in tables
        # 幂等：再跑一次不报错。
        migrate_gateway(database)
        migrate_storefront(database)
        connection.close()

    def test_mysql_unreachable_raises_operational_error_without_password(self):
        database = Database("mysql://user:wrongpass123@127.0.0.1:1/marguerite")
        with pytest.raises(sqlite3.OperationalError) as excinfo:
            database.connect()
        assert "wrongpass123" not in str(excinfo.value)
