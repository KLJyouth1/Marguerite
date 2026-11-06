from __future__ import annotations

from pathlib import Path
import sqlite3


def sqlite_path(database_url: str) -> Path:
    prefix = "sqlite:///"
    if not database_url.startswith(prefix) or not database_url[len(prefix):]:
        raise ValueError("当前运行实现仅支持 sqlite:///绝对路径；MySQL 路径见未验证部署文档")
    return Path(database_url[len(prefix):])


def connect(database_url: str) -> sqlite3.Connection:
    connection = sqlite3.connect(sqlite_path(database_url), timeout=5)
    connection.row_factory = sqlite3.Row
    connection.execute("PRAGMA foreign_keys = ON")
    return connection
