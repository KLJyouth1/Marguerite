"""数据库连接入口：按 DATABASE_URL 在 sqlite 与 mysql 之间切换。

- SQLite（开发/单机默认）：返回原生 ``sqlite3`` 连接（与旧行为一致，
  另加 WAL + busy_timeout，与 ``app.multitenant.db.Database`` 的 SQLite
  路径对齐；WAL 是文件属性，重复设置无副作用）。
- MySQL（生产多节点目标）：返回 ``app.multitenant.db.Connection`` 包装
  （经 ``sqlcompat`` 翻译；调用方用 ``execute/fetchone/close/commit``
  即可，两种连接的接口一致）。

``sqlite_path()`` 保留给只支持 SQLite 的调用方（如离线导出脚本）。
"""
from __future__ import annotations

from pathlib import Path
import sqlite3

from app.multitenant.db import Connection, Database
from app import sqlcompat


def sqlite_path(database_url: str) -> Path:
    prefix = "sqlite:///"
    if not database_url.startswith(prefix) or not database_url[len(prefix):]:
        raise ValueError("当前函数仅支持 sqlite:///绝对路径")
    return Path(database_url[len(prefix):])


def connect(database_url: str) -> sqlite3.Connection | Connection:
    params = sqlcompat.parse_database_url(database_url)
    if params["dialect"] == "sqlite":
        connection = sqlite3.connect(sqlite_path(database_url), timeout=5)
        connection.row_factory = sqlite3.Row
        connection.execute("PRAGMA foreign_keys = ON")
        connection.execute("PRAGMA journal_mode=WAL")
        connection.execute("PRAGMA busy_timeout=5000")
        return connection
    return Database(database_url).connect()
