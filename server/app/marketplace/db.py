"""市场持久层迁移。

与 `app.gateway` 的做法一致：独立迁移入口、幂等执行，由 `create_app` 与
`scripts/migrate.py` 共同调用；不在此处 commit，交给调用方的事务边界。
"""
from __future__ import annotations

import hashlib
from pathlib import Path
import sqlite3

MIGRATION_PATH = Path(__file__).with_name("migrations") / "001_marketplace.sql"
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
        raise sqlite3.Error("marketplace 迁移包含不完整 SQL 语句")


def _backfill_agreement_hashes(connection: sqlite3.Connection) -> None:
    """协议正文哈希必须来自真实正文，种子里的占位值在首次迁移时纠正。"""
    rows = connection.execute(
        "SELECT code, version, body FROM market_agreement_versions WHERE body_sha256=?",
        (PLACEHOLDER_SHA256,),
    ).fetchall()
    for row in rows:
        code, version, body = row[0], row[1], row[2]
        digest = hashlib.sha256(body.encode("utf-8")).hexdigest()
        connection.execute(
            "UPDATE market_agreement_versions SET body_sha256=? WHERE code=? AND version=?",
            (digest, code, version),
        )


def _column_names(connection: sqlite3.Connection, table: str) -> set[str]:
    return {row[1] for row in connection.execute(f"PRAGMA table_info({table})").fetchall()}


def _ensure_columns(connection: sqlite3.Connection) -> None:
    """旧库补列：CREATE TABLE IF NOT EXISTS 不会给已存在的表加字段。"""
    buyer_token_columns = _column_names(connection, "market_buyer_tokens")
    additions = (
        ("market_products", "first_published_at", "TEXT"),
        ("market_orders", "refund_requested_at", "TEXT"),
        ("market_orders", "refund_request_note", "VARCHAR(500) NOT NULL DEFAULT ''"),
        ("market_licenses", "version", "VARCHAR(191) NOT NULL DEFAULT ''"),
        # 匿名下单令牌只能访问签发它的订单；历史令牌首次补列时统一吊销。
        ("market_buyer_tokens", "order_id", "VARCHAR(191) NOT NULL DEFAULT ''"),
    )
    for table, column, ddl in additions:
        if column in _column_names(connection, table):
            continue
        connection.execute(f"ALTER TABLE {table} ADD COLUMN {column} {ddl}")
    if "order_id" not in buyer_token_columns:
        # 旧令牌全部由匿名下单签发，无法证明邮箱所有权。加列后统一吊销，
        # 已登录用户可通过站点会话继续管理购买；新账号级令牌在此之后签发。
        connection.execute(
            "UPDATE market_buyer_tokens SET revoked_at=COALESCE(revoked_at, CURRENT_TIMESTAMP) "
            "WHERE order_id=''"
        )


def _backfill_market_columns(connection: sqlite3.Connection) -> None:
    connection.execute(
        "UPDATE market_products SET first_published_at=published_at "
        "WHERE first_published_at IS NULL AND published_at IS NOT NULL"
    )
    connection.execute(
        "UPDATE market_licenses SET version=COALESCE("
        "(SELECT p.current_version FROM market_products p WHERE p.id=market_licenses.product_id), '') "
        "WHERE version=''"
    )


def migrate_marketplace(connection: sqlite3.Connection) -> None:
    for statement in _statements(MIGRATION_PATH.read_text(encoding="utf-8")):
        connection.execute(statement)
    _ensure_columns(connection)
    _backfill_market_columns(connection)
    _backfill_agreement_hashes(connection)
