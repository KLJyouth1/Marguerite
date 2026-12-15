"""站点层迁移（启动路径 + 手动脚本共用同一实现）。

历史背景：站点表（``campaigns`` / ``license_tiers`` / ``assets`` / ``admin_users``
/ ``license_users`` / ``licenses`` / ``activation_tokens`` 等 18 张）过去只能靠
``server/scripts/migrate.py`` 手动建立。这留下一个必须人肉介入的空窗：

* 新库首次启动时 ``ensure_owner()`` 会因 ``admin_users`` 不存在而抛 ``no such table``；
* 健康检查场景下又不能让「数据库不可用」被悄悄变成「自动建库成功」。

本模块把这一步并入启动流程，并守住三条红线：

1. **幂等**：schema 全部 ``CREATE TABLE IF NOT EXISTS`` / ``CREATE INDEX IF NOT
   EXISTS``，重复执行无副作用，因此不需要版本门（版本门反而会失真：表被手工
   删掉但版本行还在时会漏建）。
2. **绝不覆盖运营数据**：seed 只执行 ``INSERT OR IGNORE`` 族语句。遇到其它写语句
   一律抛错而不是静默跳过 —— 静默跳过属于漏报，会让「seed 失效」长期无人发现。
   历史上 ``seed.sql`` 曾用无条件 ``UPDATE ... SET feature_keys_json=...`` 回写档位
   权益，那会把后台改过的值冲掉，已移除。
3. **fail-closed**：迁移后校验必需表齐全，缺失即抛 ``RuntimeError`` 并给出修复
   命令，绝不带着残缺库继续对外提供服务。
"""
from __future__ import annotations

from pathlib import Path
import sqlite3

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_SCHEMA = ROOT / "db" / "schema.sql"
DEFAULT_SEED = ROOT / "db" / "seed.sql"

#: 站点层必需表。任何一张缺失都说明库处于残缺态（现场库曾出现 47 张表里
#: 一张站点表都没有的情况），此时对外提供 API 只会产出 500。
REQUIRED_TABLES: tuple[str, ...] = (
    "campaigns",
    "license_tiers",
    "assets",
    "downloads",
    "asset_access_audit",
    "admin_users",
    "admin_sessions",
    "admin_login_limits",
    "admin_audit",
    "email_messages",
    "email_consent_events",
    "applications",
    "invites",
    "trials",
    "license_tier_revocations",
    "invite_grants",
    "license_users",
    "licenses",
    "activation_tokens",
    "desktop_device_grants",
    "desktop_devices",
)

#: seed 阶段唯一允许的写语句形态。``INSERT OR REPLACE`` 会删旧行重建，
#: 主键冲突时等于覆盖运营数据，因此也不在白名单内。
_SEED_ALLOWED = "INSERT OR IGNORE"


def sql_statements(text: str) -> list[str]:
    """按 ``sqlite3.complete_statement`` 切分 SQL，保留注释与多行语句。"""
    buffer = ""
    statements: list[str] = []
    for line in text.splitlines(keepends=True):
        buffer += line
        if sqlite3.complete_statement(buffer):
            if buffer.strip():
                statements.append(buffer)
            buffer = ""
    if buffer.strip():
        raise sqlite3.Error("SQL 语句不完整（缺少结尾分号）")
    return statements


def _table_columns(connection: sqlite3.Connection, table: str) -> set[str]:
    return {row[1] for row in connection.execute(f"PRAGMA table_info({table})").fetchall()}


def ensure_added_columns(connection: sqlite3.Connection) -> None:
    """补齐``CREATE TABLE IF NOT EXISTS``无法新增的历史列（幂等）。"""
    asset_columns = _table_columns(connection, "assets")
    if "visibility" not in asset_columns:
        connection.execute(
            "ALTER TABLE assets ADD COLUMN visibility TEXT NOT NULL DEFAULT 'public' "
            "CHECK (visibility IN ('public', 'private', 'organization'))"
        )
    tier_columns = _table_columns(connection, "license_tiers")
    if "feature_keys_json" not in tier_columns:
        connection.execute(
            "ALTER TABLE license_tiers ADD COLUMN feature_keys_json TEXT NOT NULL DEFAULT '[]'"
        )
    # feature_denied_json 此前只由多租户阶段 prepare_tier_ladder 按守卫添加；
    # 全新库上 007 执行时站点表尚未创建被跳过（2026-12-07 实测 MySQL 迁移
    # 复制 license_tiers 报 1054），站点层守卫一并幂等补齐。
    if "feature_denied_json" not in tier_columns:
        connection.execute(
            "ALTER TABLE license_tiers ADD COLUMN feature_denied_json TEXT NOT NULL DEFAULT '[]'"
        )
    email_columns = _table_columns(connection, "email_messages")
    if "base_url_snapshot" not in email_columns:
        connection.execute(
            "ALTER TABLE email_messages ADD COLUMN base_url_snapshot TEXT NOT NULL DEFAULT ''"
        )
    # 官网活动位（2026-11-14）：描述/CTA/折扣必须落表，由后台维护，
    # /api/campaigns 只读数据库，不再由接口层拼示例值。
    campaign_columns = _table_columns(connection, "campaigns")
    for name, ddl in (
        ("description", "TEXT NOT NULL DEFAULT ''"),
        ("cta_label", "TEXT NOT NULL DEFAULT ''"),
        ("cta_url", "TEXT NOT NULL DEFAULT ''"),
        ("discount_percent", "INTEGER NOT NULL DEFAULT 0"),
        ("discount_code", "TEXT NOT NULL DEFAULT ''"),
        ("discount_note", "TEXT NOT NULL DEFAULT ''"),
    ):
        if name not in campaign_columns:
            connection.execute(f"ALTER TABLE campaigns ADD COLUMN {name} {ddl}")
    user_columns = _table_columns(connection, "license_users")
    if "mt_user_id" not in user_columns:
        connection.execute("ALTER TABLE license_users ADD COLUMN mt_user_id TEXT")
    if "mt_org_id" not in user_columns:
        connection.execute("ALTER TABLE license_users ADD COLUMN mt_org_id TEXT")
    # 旧库可能已有同一邮箱的两套账号；桥接只认 mt_user_id，不能给邮箱强加唯一桥接。
    connection.execute(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_license_users_mt_user "
        "ON license_users(mt_user_id) WHERE mt_user_id IS NOT NULL"
    )
    license_columns = _table_columns(connection, "licenses")
    if "source" not in license_columns:
        connection.execute(
            "ALTER TABLE licenses ADD COLUMN source TEXT NOT NULL DEFAULT 'manual'"
        )
    # 管理员二次密钥（2026-11-22）：口令只是第一因子；后台静态页与所有
    # 管理 API 还要求本次会话已用 168 位密钥文件完成第二因子。历史会话
    # 没有 mfa_verified_at，因此升级后必须重新走两步登录。
    admin_columns = _table_columns(connection, "admin_users")
    for name, ddl in (
        ("key_hash", "TEXT NOT NULL DEFAULT ''"),
        ("key_fingerprint", "TEXT NOT NULL DEFAULT ''"),
        ("key_issued_at", "TEXT"),
        ("key_rotated_at", "TEXT"),
    ):
        if name not in admin_columns:
            connection.execute(f"ALTER TABLE admin_users ADD COLUMN {name} {ddl}")
    session_columns = _table_columns(connection, "admin_sessions")
    if "mfa_verified_at" not in session_columns:
        connection.execute("ALTER TABLE admin_sessions ADD COLUMN mfa_verified_at TEXT")


def _strip_sql_comments(statement: str) -> str:
    """去掉整行 ``--`` 注释；返回空串表示该块是纯注释。"""
    lines = [line for line in statement.splitlines() if not line.strip().startswith("--")]
    return "\n".join(lines).strip()


def _assert_seed_is_idempotent(body: str) -> None:
    head = " ".join(body.split()[:3]).upper()
    if not head.startswith(_SEED_ALLOWED):
        raise sqlite3.Error(
            "seed.sql 只允许 INSERT OR IGNORE 语句；"
            f"发现非幂等写语句会覆盖运营数据，已中止：{head or '<empty>'}"
        )


def migrate_site_schema(
    connection: sqlite3.Connection,
    *,
    schema_path: Path = DEFAULT_SCHEMA,
    seed_path: Path = DEFAULT_SEED,
    apply_seed: bool = True,
) -> None:
    """在同一调用方事务内建立/升级站点表。

    调用方负责 ``BEGIN IMMEDIATE`` 与 ``commit``/``rollback`` —— 与
    ``app.multitenant.db.migrate_connection`` 的事务约定保持一致，便于在启动
    路径上一次事务内完成「站点表 + mt_* + gw_* + market_*」。
    """
    schema = schema_path.read_text(encoding="utf-8")
    for statement in sql_statements(schema):
        body = _strip_sql_comments(statement)
        if body:
            connection.execute(body)
    ensure_added_columns(connection)
    if not apply_seed:
        return
    seed = seed_path.read_text(encoding="utf-8")
    for statement in sql_statements(seed):
        body = _strip_sql_comments(statement)
        if not body:
            continue
        _assert_seed_is_idempotent(body)
        connection.execute(body)


def missing_tables(connection: sqlite3.Connection) -> list[str]:
    present = {
        row[0]
        for row in connection.execute(
            "SELECT name FROM sqlite_master WHERE type='table'"
        ).fetchall()
    }
    return [name for name in REQUIRED_TABLES if name not in present]


def assert_site_schema(connection: sqlite3.Connection) -> None:
    """fail-closed 校验：残缺库不允许启动。"""
    missing = missing_tables(connection)
    if not missing:
        return
    raise RuntimeError(
        "站点库残缺，缺少 "
        f"{len(missing)} 张必需表：{', '.join(missing)}。"
        "修复：MARGUERITE_AUTO_MIGRATE=true 重启，或手动执行 "
        "`python server/scripts/migrate.py --export`。"
    )
