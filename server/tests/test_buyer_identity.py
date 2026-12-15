"""买家身份映射（buyer_identity）契约测试。

锁定 P0-1 的三条红线：
1. 建表幂等（多连接首启不会因重复建表失败）；
2. 同一邮箱在站点账号 / 桌面授权 / 市场订单三处指向同一个身份行；
3. 后到的空绑定不得抹掉已有绑定（COALESCE 语义），且不冲突的邮箱永不合并。
"""
from __future__ import annotations

import sqlite3

import pytest

from app import buyer_identity


@pytest.fixture()
def connection() -> sqlite3.Connection:
    conn = sqlite3.connect(":memory:")
    conn.row_factory = sqlite3.Row
    yield conn
    conn.close()


def test_ensure_schema_is_idempotent(connection: sqlite3.Connection) -> None:
    buyer_identity.ensure_schema(connection)
    buyer_identity.ensure_schema(connection)
    tables = {
        row["name"]
        for row in connection.execute(
            "SELECT name FROM sqlite_master WHERE type='table' AND name='buyer_identity'"
        )
    }
    assert tables == {"buyer_identity"}


def test_upsert_merges_three_identity_sources(connection: sqlite3.Connection) -> None:
    row = buyer_identity.upsert(connection, "Buyer@Example.INVALID", mt_user_id="mt_1", mt_org_id="org_1")
    assert row["email"] == "buyer@example.invalid"
    row = buyer_identity.upsert(connection, "buyer@example.invalid", license_user_id="lic_1")
    assert row["mt_user_id"] == "mt_1", "后到的空 mt 绑定不得抹掉已有值"
    assert row["mt_org_id"] == "org_1"
    assert row["license_user_id"] == "lic_1"
    assert buyer_identity.find_by_mt_user(connection, "mt_1")["id"] == row["id"]
    assert buyer_identity.find_by_license_user(connection, "lic_1")["id"] == row["id"]
    # 后到的非空值也不能把已有主体改成另一个用户/组织，否则跨账号懒回填会越权合并。
    protected = buyer_identity.upsert(
        connection, "buyer@example.invalid",
        mt_user_id="mt_other", mt_org_id="org_other", license_user_id="lic_other",
    )
    assert protected["mt_user_id"] == "mt_1"
    assert protected["mt_org_id"] == "org_1"
    assert protected["license_user_id"] == "lic_1"


def test_identity_id_is_stable_and_creates_on_demand(connection: sqlite3.Connection) -> None:
    first = buyer_identity.identity_id(connection, "new@example.invalid")
    second = buyer_identity.identity_id(connection, "  NEW@example.invalid ")
    assert first == second
    assert buyer_identity.resolve(connection, "NEW@example.invalid")["id"] == first


def test_resolve_does_not_create_rows(connection: sqlite3.Connection) -> None:
    buyer_identity.ensure_schema(connection)
    assert buyer_identity.resolve(connection, "ghost@example.invalid") is None
    count = connection.execute("SELECT COUNT(*) AS n FROM buyer_identity").fetchone()["n"]
    assert count == 0


def test_same_owner_is_case_insensitive_and_never_cross_merges(connection: sqlite3.Connection) -> None:
    assert buyer_identity.same_owner(connection, "A@B.invalid", " a@b.invalid ") is True
    assert buyer_identity.same_owner(connection, "a@b.invalid", "a+alias@b.invalid") is False
    assert buyer_identity.same_owner(connection, "", "a@b.invalid") is False


def test_upsert_requires_email(connection: sqlite3.Connection) -> None:
    with pytest.raises(ValueError):
        buyer_identity.upsert(connection, "   ")
