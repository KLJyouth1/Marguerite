"""ERP 测试夹具：复用 multitenant 的 db / mt_client / register（同一迁移器、同一底座）。

2026-11-30 起 `sqlcompat.parse_database_url` 已放行 Windows 盘符绝对路径，
multitenant 夹具的 tmp_path URL 在本机可直接使用。
"""

from __future__ import annotations

from pathlib import Path
import sys

SERVER = Path(__file__).resolve().parents[2]
if str(SERVER) not in sys.path:
    sys.path.insert(0, str(SERVER))

# pytest 夹具转发。
from tests.multitenant.conftest import db, mt_client, register  # noqa: E402,F401


def grant_erp_role(database, org_id: str, user_id: str, role: str) -> None:
    """库内直写 ERP 角色授权行（成员管理端点另有覆盖）。"""
    from app.multitenant.util import now_ms

    with database.connection() as connection:
        connection.execute(
            """INSERT INTO erp_members(org_id,user_id,role,created_at_ms) VALUES(?,?,?,?)
            ON CONFLICT(org_id,user_id) DO UPDATE SET role=excluded.role""",
            (org_id, user_id, role, now_ms()),
        )
        connection.commit()
