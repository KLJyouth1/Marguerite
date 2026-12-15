"""生态市场迁移：与 marketplace 同样的幂等入口，由启动路径与迁移脚本共同调用。"""
from __future__ import annotations

import hashlib
from pathlib import Path
import sqlite3

MIGRATION_DIR = Path(__file__).with_name("migrations")
MIGRATION_PATH = MIGRATION_DIR / "001_ecosystem.sql"
PLACEHOLDER_SHA256 = "0" * 64


def _statements(text: str):
    buffer = ""
    for line in text.splitlines(keepends=True):
        buffer += line
        if sqlite3.complete_statement(buffer):
            if buffer.strip():
                yield buffer.strip()
            buffer = ""
    if buffer.strip():
        lines = [line.strip() for line in buffer.splitlines()]
        if any(line and not line.startswith("--") for line in lines):
            raise sqlite3.Error("ecosystem 迁移包含不完整 SQL 语句")


def _backfill_agreement_hashes(connection: sqlite3.Connection) -> None:
    rows = connection.execute(
        "SELECT code, version, body FROM eco_agreements WHERE body_sha256=?",
        (PLACEHOLDER_SHA256,),
    ).fetchall()
    for row in rows:
        digest = hashlib.sha256(row[2].encode("utf-8")).hexdigest()
        connection.execute(
            "UPDATE eco_agreements SET body_sha256=? WHERE code=? AND version=?",
            (digest, row[0], row[1]),
        )


def _ensure_columns(connection: sqlite3.Connection) -> None:
    """旧库补列：CREATE TABLE IF NOT EXISTS 不会给已存在的表加字段。"""
    tables = {
        row[0]
        for row in connection.execute(
            "SELECT name FROM sqlite_master WHERE type='table' AND name LIKE 'eco_%'"
        ).fetchall()
    }
    additions = (
        ("eco_listings", "is_demo", "INTEGER NOT NULL DEFAULT 0"),
        ("eco_listings", "sha256", "TEXT NOT NULL DEFAULT ''"),
        ("eco_listings", "size_bytes", "INTEGER NOT NULL DEFAULT 0"),
        ("eco_entitlements", "used_seconds", "INTEGER NOT NULL DEFAULT 0"),
        ("eco_orders", "revoked_reason", "VARCHAR(500) NOT NULL DEFAULT ''"),
        # 钱包支付实际扣款组织；历史行留空，退款时只能从原扣款分录回查。
        ("eco_orders", "payment_org_id", "VARCHAR(191) NOT NULL DEFAULT ''"),
        ("eco_wallet_ledger", "amount_minor", "INTEGER NOT NULL DEFAULT 0"),
    )
    for table, column, ddl in additions:
        if table not in tables:
            continue
        names = {row[1] for row in connection.execute(f"PRAGMA table_info({table})").fetchall()}
        if column in names:
            continue
        connection.execute(f"ALTER TABLE {table} ADD COLUMN {column} {ddl}")
    # 旧兑换记录只记了 credits_delta_cents；补成显式金额，否则每日上限会在升级后
    # 突然把历史扣款当成 0，导致同一天可以重复超买。
    if "eco_wallet_ledger" in tables:
        connection.execute(
            "UPDATE eco_wallet_ledger SET amount_minor=ABS(credits_delta_cents) "
            "WHERE kind='exchange_credits' AND amount_minor=0 AND credits_delta_cents<0"
        )


def _purge_demo_data(connection: sqlite3.Connection) -> None:
    """删除历史遗留的演示商品与示例工作室。

    旧版迁移写入过 demo-studio 与 13 条 example.com 占位商品；这些行在非生产
    环境会直接出现在货架上。清理是幂等的：没有匹配行时什么也不做。
    """
    # LIKE 通配符走参数绑定：裸 % 会被 PyMySQL 当成 printf 格式符展开
    # （not enough arguments for format string，2026-12-07 实测）。
    demo_ids = [
        row[0]
        for row in connection.execute(
            "SELECT id FROM eco_listings "
            "WHERE is_demo=1 OR id LIKE ? OR external_url LIKE ?",
            ("demo-%", "%example.com%"),
        ).fetchall()
    ]
    if demo_ids:
        placeholders = ",".join("?" for _ in demo_ids)
        for table in (
            "eco_listing_versions",
            "eco_orders",
            "eco_entitlements",
            "eco_reviews",
            "eco_game_runs",
            "eco_moderation_events",
        ):
            connection.execute(
                f"DELETE FROM {table} WHERE listing_id IN ({placeholders})", demo_ids
            )
        connection.execute(
            f"DELETE FROM eco_listings WHERE id IN ({placeholders})", demo_ids
        )
    connection.execute(
        "DELETE FROM eco_payouts WHERE creator_id='demo-studio' OR creator_id LIKE ?",
        ("demo-%",),
    )
    connection.execute(
        "DELETE FROM eco_creators "
        "WHERE id='demo-studio' OR id LIKE ? OR email='studio@marguerite.local'",
        ("demo-%",),
    )


def _ensure_indexes(connection: sqlite3.Connection) -> None:
    """补唯一约束，并先清理旧库里的重复行。

    `CREATE UNIQUE INDEX IF NOT EXISTS` 在已有重复数据时会直接失败，
    所以先去重（同一订单同一用户保留最早一条），再建部分唯一索引。
    order_id 为空的历史评价不参与约束。
    """
    # MySQL 没有 rowid：用 id（TEXT PRIMARY KEY）做去重锚点。SQLite 保留
    # MIN(rowid)（最早插入的一条），MySQL 保留每组字典序最小的 id——两边
    # “留一条、删其余”的效果一致，只是留下的具体行不同（重复行是缺约束时
    # 攒下的脏数据，内容等价）；eco_reviews 没有数值时间戳，无法按插入
    # 顺序取舍，见设计文档。派生表包一层是为绕开 MySQL “UPDATE/DELETE
    # 不能在 FROM 子句里直接引用目标表”的限制。
    if getattr(connection, "dialect", "sqlite") == "mysql":
        connection.execute(
            """DELETE FROM eco_reviews WHERE order_id<>'' AND id NOT IN (
                   SELECT id FROM (
                       SELECT MIN(id) AS id FROM eco_reviews
                       WHERE order_id<>'' GROUP BY order_id, user_id
                   ) AS keepers
               )"""
        )
    else:
        connection.execute(
            """DELETE FROM eco_reviews WHERE order_id<>'' AND rowid NOT IN (
                   SELECT MIN(rowid) FROM eco_reviews WHERE order_id<>'' GROUP BY order_id, user_id
               )"""
        )
    connection.execute(
        "CREATE UNIQUE INDEX IF NOT EXISTS idx_eco_reviews_order_user "
        "ON eco_reviews (order_id, user_id) WHERE order_id<>''"
    )


def migrate_ecosystem(connection: sqlite3.Connection) -> None:
    # 迁移按文件名顺序执行；每个文件都必须可重复运行（IF NOT EXISTS / INSERT OR IGNORE）。
    for path in sorted(MIGRATION_DIR.glob("*.sql")):
        for statement in _statements(path.read_text(encoding="utf-8")):
            connection.execute(statement)
    _ensure_columns(connection)
    _purge_demo_data(connection)
    _backfill_agreement_hashes(connection)
    _ensure_indexes(connection)
