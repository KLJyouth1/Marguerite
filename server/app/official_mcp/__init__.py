"""独立的官方 MCP 开发者接入域。

不依赖网关套餐门槛，不复用 ``gw_api_keys``。表结构见 ``schema.sql``；
主会话负责在统一迁移入口中执行该文件，并把身份、CSRF、邮箱验证和 SMTP
适配器接到应用服务层。
"""

from pathlib import Path

from .errors import MCPError

__all__ = ["MCPError", "migrate"]


def migrate(database) -> None:
    """在现有多租户连接上幂等执行官方 MCP 表结构。

    与 gateway/marketplace 的迁移方式一致：由调用方传入已配置方言的 Database。
    目前 schema 使用通用 SQLite DDL；MySQL/PostgreSQL 上线前必须经 sqlcompat 验证，
    不能把「SQLite 可执行」直接等同于其它数据库已验收。
    """
    ddl = (Path(__file__).resolve().parent / "schema.sql").read_text(encoding="utf-8")
    with database.transaction() as connection:
        for statement in _statements(ddl):
            connection.execute(statement)


def _statements(ddl: str):
    import sqlite3

    buffer = ""
    for line in ddl.splitlines(keepends=True):
        buffer += line
        if sqlite3.complete_statement(buffer):
            if buffer.strip():
                yield buffer.strip()
            buffer = ""
    if buffer.strip():
        raise RuntimeError("official_mcp schema.sql contains an incomplete statement")
