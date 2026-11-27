from __future__ import annotations

import pytest

from app.billing import accounts
from app.errors import ApiError
from app.gateway import metering
from app.gateway.db import migrate_gateway
from app.multitenant.db import Database
from app.multitenant.util import now_ms

AT = now_ms()
PERIOD_START = AT - 1_000
PERIOD_END = AT + 30 * 24 * 60 * 60 * 1000


@pytest.fixture
def db(tmp_path):
    database = Database(f"sqlite:///{(tmp_path / 'gateway.db').as_posix()}")
    database.migrate()
    migrate_gateway(database)
    with database.transaction() as connection:
        connection.execute(
            "INSERT INTO mt_orgs(id,name,status,created_at_ms,updated_at_ms) VALUES('org1','Org','active',?,?)",
            (AT, AT),
        )
        connection.execute(
            """INSERT INTO mt_quota_balances
            (org_id,unit,period_start_ms,period_end_ms,granted,consumed,soft_limit,hard_limit,overage_policy,updated_at_ms)
            VALUES('org1','token',?,?,10,0,10,10,'reject',?)""",
            (PERIOD_START, PERIOD_END, AT),
        )
        accounts.topup(connection, org_id="org1", amount_minor=1000, idempotency_key="seed-topup",
                       actor_type="admin", actor_id="test", at_ms=AT)
        # 夹具直接写余额，必须同时补一条 grant 账本行，否则
        # SUM(delta) == granted-consumed 这条不变量从一开始就不成立。
        connection.execute(
            """INSERT INTO mt_quota_ledger
            (id,org_id,unit,period_start_ms,granted_delta,consumed_delta,delta,
             reason,source_type,source_id,created_at_ms)
            VALUES('seed-grant','org1','token',?,10,0,10,'grant','period','seed-grant',?)""",
            (PERIOD_START, AT),
        )
    return database


def seed_consumed(connection, tokens: int, source_id: str) -> None:
    """种一条已消费记录：余额与账本同向，保持不变量可断言。"""
    connection.execute(
        "UPDATE mt_quota_balances SET consumed=consumed+? WHERE org_id='org1' AND unit='token'",
        (tokens,),
    )
    connection.execute(
        """INSERT INTO mt_quota_ledger
        (id,org_id,unit,period_start_ms,granted_delta,consumed_delta,delta,
         reason,source_type,source_id,created_at_ms)
        VALUES(?, 'org1','token',?,0,?,?,'consumption','usage',?,?)""",
        (f"seed-{source_id}", PERIOD_START, tokens, -tokens, source_id, AT),
    )


def ledger_and_balance_net(connection) -> tuple[int, int]:
    """返回 (账本 SUM(delta), 余额 granted-consumed)，两者必须相等。"""
    ledger = connection.execute(
        "SELECT COALESCE(SUM(delta),0) FROM mt_quota_ledger WHERE org_id='org1' AND unit='token'"
    ).fetchone()[0]
    balance = connection.execute(
        "SELECT granted-consumed FROM mt_quota_balances WHERE org_id='org1' AND unit='token'"
    ).fetchone()[0]
    return int(ledger), int(balance)


def quota(db):
    with db.connection() as connection:
        return dict(connection.execute(
            "SELECT granted,consumed FROM mt_quota_balances WHERE org_id='org1' AND unit='token'"
        ).fetchone())


def wallet(db):
    with db.connection() as connection:
        return accounts.balance_of(connection, "org1")["balance_minor"]


def test_reserve_rejects_request_id_owned_by_another_org(db):
    with db.transaction() as connection:
        metering.reserve(connection, request_id="shared-request", org_id="org1",
                         key_id="key-1", tokens=1, micros=100, at_ms=AT)
    with pytest.raises(ApiError) as caught:
        with db.transaction() as connection:
            metering.reserve(connection, request_id="shared-request", org_id="org2",
                             key_id="key-2", tokens=1, micros=100, at_ms=AT)
    assert caught.value.code == "IDEMPOTENCY_CONFLICT"


def test_reserve_allows_pure_quota_without_wallet(db):
    with db.transaction() as connection:
        reserved = metering.reserve(connection, request_id="r-quota", org_id="org1", key_id="k",
                                    tokens=5, micros=50_000, at_ms=AT)
        assert reserved["reserved_minor"] == 0
        settled = metering.settle(connection, request_id="r-quota", tokens=5, micros=50_000, at_ms=AT)
    assert settled["quota_tokens"] == 5
    assert settled["wallet_tokens"] == 0
    assert settled["wallet_minor"] == 0
    assert settled["overage"] is False
    assert quota(db) == {"granted": 10, "consumed": 5}
    assert wallet(db) == 1000


def test_overage_only_charges_wallet_for_uncovered_tokens(db):
    with db.transaction() as connection:
        seed_consumed(connection, 8, "seed-8")
        reserved = metering.reserve(connection, request_id="r-over", org_id="org1", key_id="k",
                                    tokens=5, micros=100_000, at_ms=AT)
        assert reserved["reserved_minor"] == 6  # 3/5 的金额 = 60000 micros = 6 分
        settled = metering.settle(connection, request_id="r-over", tokens=5, micros=100_000, at_ms=AT)
    assert settled["quota_tokens"] == 2
    assert settled["wallet_tokens"] == 3
    assert settled["wallet_minor"] == 6
    assert settled["overage"] is True
    assert quota(db) == {"granted": 10, "consumed": 10}
    assert wallet(db) == 994


def test_wallet_insufficient_rejects_instead_of_silently_passing(db):
    with db.transaction() as connection:
        seed_consumed(connection, 10, "seed-10")
        connection.execute("UPDATE mt_accounts SET balance_minor=5 WHERE id='org:org1:CNY'")
        with pytest.raises(ApiError) as exc:
            metering.reserve(connection, request_id="r-poor", org_id="org1", key_id="k",
                             tokens=5, micros=100_000, at_ms=AT)
    assert exc.value.code == "BALANCE_INSUFFICIENT"
    with db.connection() as connection:
        assert connection.execute("SELECT 1 FROM gw_reservations WHERE request_id='r-poor'").fetchone() is None


def test_settle_is_idempotent_and_charges_once(db):
    with db.transaction() as connection:
        metering.reserve(connection, request_id="r-dup", org_id="org1", key_id="k",
                         tokens=5, micros=50_000, at_ms=AT)
        first = metering.settle(connection, request_id="r-dup", tokens=5, micros=50_000, at_ms=AT)
        second = metering.settle(connection, request_id="r-dup", tokens=5, micros=50_000, at_ms=AT)
    assert first["duplicate"] is False
    assert second["duplicate"] is True
    assert quota(db) == {"granted": 10, "consumed": 5}
    assert wallet(db) == 1000


def test_refund_restores_quota_and_wallet_once(db):
    with db.transaction() as connection:
        seed_consumed(connection, 8, "seed-8-refund")
        metering.reserve(connection, request_id="r-refund", org_id="org1", key_id="k",
                         tokens=5, micros=100_000, at_ms=AT)
        metering.settle(connection, request_id="r-refund", tokens=5, micros=100_000, at_ms=AT)
        before_refund = ledger_and_balance_net(connection)
        metering.refund(connection, request_id="r-refund", reverse_tokens=5, reverse_micros=100_000, at_ms=AT)
        again = metering.refund(connection, request_id="r-refund", reverse_tokens=5, reverse_micros=100_000, at_ms=AT)
        after_refund = ledger_and_balance_net(connection)
    assert again["duplicate"] is True
    assert quota(db) == {"granted": 10, "consumed": 8}
    assert wallet(db) == 1000
    # 冲正前后账本 SUM(delta) 都必须等于余额 granted-consumed：
    # 结算后 = 10-8-2 = 0；冲正 2 后 = 2 且余额 10-8 = 2。
    assert before_refund == (0, 0)
    assert after_refund == (2, 2)
