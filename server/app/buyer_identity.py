"""买家身份映射：把三套各自为政的账号收敛到同一张 `buyer_identity` 表。

背景（P0-1）：站点账号 `mt_users`、桌面授权账号 `license_users`、市场订单的
`market_orders.buyer_email` 过去互不相通 —— 同一个人用同一邮箱在三处是三个
互不知道的实体，于是「知道订单 ID 就能支付」「换个邮箱就能激活别人的许可」
这类越权不需要任何技巧。本模块只做一件事：**以规范化邮箱为唯一键**，把三处
的标识记到同一行上，供归属校验与买家自助查询使用。

设计约束：
- **只增不改**：`ensure_schema` 用 `CREATE TABLE IF NOT EXISTS`，不改任何既有表；
  历史行在首次被引用时按需补建（lazy backfill），不做一次性批量迁移。
- **不覆盖已有绑定**：`upsert` 用 `COALESCE(excluded.x, 旧值)`，后到的空值
  不会把已经写好的 mt_user_id / license_user_id 抹掉。
- **规范化只做大小写与首尾空白**：`COLLATE NOCASE` 已保证 SQL 侧比较一致；
  不在这一层做「gmail 点号归一」之类的推断，避免把两个真实不同的邮箱合并。
"""

from __future__ import annotations

import sqlite3

from .multitenant.util import new_id, now_ms

SCHEMA = """
CREATE TABLE IF NOT EXISTS buyer_identity (
    id TEXT PRIMARY KEY,
    email TEXT NOT NULL COLLATE NOCASE UNIQUE,
    mt_user_id TEXT,
    mt_org_id TEXT,
    license_user_id TEXT,
    created_at_ms INTEGER NOT NULL,
    updated_at_ms INTEGER NOT NULL
);
CREATE INDEX IF NOT EXISTS idx_buyer_identity_mt_user ON buyer_identity(mt_user_id);
CREATE INDEX IF NOT EXISTS idx_buyer_identity_license_user ON buyer_identity(license_user_id);
"""


def normalize_email(value: str) -> str:
    """与三处注册/下单路径同一口径：去首尾空白 + 小写。"""
    return (value or "").strip().lower()


def ensure_schema(connection: sqlite3.Connection) -> None:
    """幂等建表。多连接并发首启也安全（IF NOT EXISTS）。"""
    connection.executescript(SCHEMA)


def _safe_fetchone(
    connection: sqlite3.Connection, sql: str, params: tuple[object, ...]
) -> sqlite3.Row | None:
    """只读查询：表尚未建立等价于「查无此人」，读路径不建表、不抛错。"""
    try:
        return connection.execute(sql, params).fetchone()
    except sqlite3.OperationalError as exc:
        if "no such table" in str(exc).lower():
            return None
        raise


def resolve(connection: sqlite3.Connection, email: str) -> sqlite3.Row | None:
    """按邮箱查身份行；不存在返回 None（**不建行**，读路径无副作用）。"""
    normalized = normalize_email(email)
    if not normalized:
        return None
    return _safe_fetchone(
        connection, "SELECT * FROM buyer_identity WHERE email=?", (normalized,)
    )


def upsert(
    connection: sqlite3.Connection,
    email: str,
    *,
    mt_user_id: str | None = None,
    mt_org_id: str | None = None,
    license_user_id: str | None = None,
) -> sqlite3.Row:
    """按邮箱插入或补全身份行；已有非空绑定不会被任何后到值覆盖。"""
    normalized = normalize_email(email)
    if not normalized:
        raise ValueError("buyer_identity.upsert 需要非空邮箱")
    ensure_schema(connection)
    at = now_ms()
    connection.execute(
        """INSERT INTO buyer_identity
        (id,email,mt_user_id,mt_org_id,license_user_id,created_at_ms,updated_at_ms)
        VALUES(?,?,?,?,?,?,?)
        ON CONFLICT(email) DO UPDATE SET
            mt_user_id=COALESCE(buyer_identity.mt_user_id, excluded.mt_user_id),
            mt_org_id=COALESCE(buyer_identity.mt_org_id, excluded.mt_org_id),
            license_user_id=COALESCE(buyer_identity.license_user_id, excluded.license_user_id),
            updated_at_ms=excluded.updated_at_ms""",
        (new_id(), normalized, mt_user_id, mt_org_id, license_user_id, at, at),
    )
    row = connection.execute(
        "SELECT * FROM buyer_identity WHERE email=?", (normalized,)
    ).fetchone()
    if row is None:  # pragma: no cover - 唯一键冲突不会走到这里
        raise sqlite3.IntegrityError(f"buyer_identity 写入后读不回: {normalized}")
    return row


def identity_id(connection: sqlite3.Connection, email: str) -> str:
    """拿到（必要时创建）身份行 ID —— 订单等表用它做归属外键。"""
    return str(upsert(connection, email)["id"])


def find_by_mt_user(connection: sqlite3.Connection, user_id: str) -> sqlite3.Row | None:
    if not user_id:
        return None
    return _safe_fetchone(
        connection, "SELECT * FROM buyer_identity WHERE mt_user_id=?", (user_id,)
    )


def find_by_license_user(connection: sqlite3.Connection, license_user_id: str) -> sqlite3.Row | None:
    if not license_user_id:
        return None
    return _safe_fetchone(
        connection, "SELECT * FROM buyer_identity WHERE license_user_id=?", (license_user_id,)
    )


def same_owner(connection: sqlite3.Connection, email_a: str, email_b: str) -> bool:
    """两个邮箱是否属于同一买家。

    判据只有两条，任一成立即视为同一主体：
    1. 规范化后完全相等（最常见）；
    2. 两行都存在且指向同一身份 ID（同一邮箱多行在唯一键下不会出现，
       但保留这条是为了将来「一个身份多邮箱」演进时判据不失效）。
    """
    left = normalize_email(email_a)
    right = normalize_email(email_b)
    if not left or not right:
        return False
    if left == right:
        return True
    a = resolve(connection, left)
    b = resolve(connection, right)
    return a is not None and b is not None and a["id"] == b["id"]
