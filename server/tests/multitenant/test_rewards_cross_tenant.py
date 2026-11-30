"""星辰积分 / 重置卡的跨租户隔离与计量不变量补测（任务#13）。

此前 rewards 只有 happy-path 与后台发放测试，缺以下高危路径：
* 跨组织读星辰总览 / 卡包必须 404 且不泄露对方余额、卡尾号；
* 拿 A 组织的重置卡口令到 B 组织兑付必须 404，且 A 卡状态不变；
* 共享成员（同时在 A、B）可读 A 卡包但「用一张」需 owner/admin（member 403）；
* 星辰扣成负数必须 409，且失败扣减**不得留下账本流水**（事务回滚）；
* delta=0 / 未知组织 / 幂等重放 / 重置卡重复使用 / 过期 / 无可重置额度的边界。

HTTP 层用 mt_client（会话 cookie + CSRF），计量不变量用 db 夹具直驱生产函数。
只读生产代码；断言含状态码 + 响应体 code + 数据库副作用。
"""
from __future__ import annotations

import sqlite3

import pytest

from app import rewards
from app.errors import ApiError
from app.multitenant.db import Database
from app.multitenant.util import now_ms

from .conftest import PASSWORD, register


def _site_db(client) -> Database:
    return Database(client.app.state.settings.database_url)


def _raw(client):
    path = client.app.state.settings.database_url.removeprefix("sqlite:///")
    connection = sqlite3.connect(path)
    connection.row_factory = sqlite3.Row
    return connection


def _register_http(client, email: str, org_name: str):
    response = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": org_name, "device_name": "pytest",
        "agreements": [
            {"code": item["code"], "version": item["version"]}
            for item in client.get("/api/eco/agreements?context=register").json()["items"]
        ],
    })
    assert response.status_code == 201, response.text
    identity = response.json()
    return identity, identity["memberships"][0]["org_id"], {"X-CSRF-Token": identity["csrf_token"]}


def _seed_org(client, org_id: str, *, stars: int = 0, cards: int = 0):
    db = _site_db(client)
    issued = []
    with db.transaction() as connection:
        if stars:
            rewards.apply(connection, org_id=org_id, delta=stars, kind="admin", reason="seed",
                          source_id=f"seed-{org_id}", actor_type="admin", actor_id="tester")
        if cards:
            issued = rewards.issue_cards(connection, org_id=org_id, count=cards, reason="seed", actor="tester")
    return issued


def _add_member(client, org_id: str, user_id: str, role: str = "member"):
    connection = _raw(client)
    try:
        connection.execute(
            "INSERT INTO mt_memberships (org_id,user_id,role,created_at_ms) VALUES (?,?,?,?)",
            (org_id, user_id, role, now_ms()),
        )
        connection.commit()
    finally:
        connection.close()


def _card_status(client, org_id: str) -> str:
    connection = _raw(client)
    try:
        row = connection.execute("SELECT status FROM mt_reset_cards WHERE org_id=?", (org_id,)).fetchone()
        return row["status"] if row is not None else ""
    finally:
        connection.close()


# --- HTTP 跨租户隔离 ---------------------------------------------------------

def test_cross_org_rewards_read_is_404_and_leaks_nothing(mt_client):
    _, org_a, _ = _register_http(mt_client, "rew-a@example.invalid", "Rew A")
    issued = _seed_org(mt_client, org_a, stars=77, cards=1)
    hint = issued[0]["code_hint"]

    # A 自己读得到（注册后会话即 A）。
    own = mt_client.get(f"/api/v1/orgs/{org_a}/rewards")
    assert own.status_code == 200, own.text
    assert own.json()["star_balance"] == 77

    # 注册 B 后会话切到 B；B 读 A 的总览必须 404，且不得带出 A 的余额/卡尾号。
    _register_http(mt_client, "rew-b@example.invalid", "Rew B")
    cross = mt_client.get(f"/api/v1/orgs/{org_a}/rewards")
    assert cross.status_code == 404, cross.text
    assert cross.json()["code"] == "ORG_NOT_FOUND"
    assert "star_balance" not in cross.json()
    assert hint not in cross.text

    # A 的数据未被跨租户读触碰。
    connection = _raw(mt_client)
    try:
        balance = connection.execute("SELECT balance FROM mt_star_balances WHERE org_id=?", (org_a,)).fetchone()["balance"]
    finally:
        connection.close()
    assert balance == 77
    assert _card_status(mt_client, org_a) == "issued"


def test_cross_org_reset_cards_list_is_404(mt_client):
    _, org_a, _ = _register_http(mt_client, "cards-a@example.invalid", "Cards A")
    _seed_org(mt_client, org_a, cards=2)
    _register_http(mt_client, "cards-b@example.invalid", "Cards B")
    cross = mt_client.get(f"/api/v1/orgs/{org_a}/reset-cards")
    assert cross.status_code == 404, cross.text
    assert cross.json()["code"] == "ORG_NOT_FOUND"
    assert "available" not in cross.json()


def test_cross_org_redeem_card_code_is_404_and_card_untouched(mt_client):
    _, org_a, _ = _register_http(mt_client, "redeem-a@example.invalid", "Redeem A")
    issued = _seed_org(mt_client, org_a, cards=1)
    code_a = issued[0]["code"]
    _, org_b, csrf_b = _register_http(mt_client, "redeem-b@example.invalid", "Redeem B")

    # 把 A 的口令拿到 B 组织兑付：口令摘要按 org 过滤，必须 404。
    cross = mt_client.post(f"/api/v1/orgs/{org_b}/reset-cards/redeem", json={"code": code_a}, headers=csrf_b)
    assert cross.status_code == 404, cross.text
    assert cross.json()["code"] == "RESET_CARD_NOT_FOUND"
    assert _card_status(mt_client, org_a) == "issued"  # A 卡未被兑付


def test_shared_member_can_read_cards_but_cannot_use(mt_client):
    _, org_a, _ = _register_http(mt_client, "shared-a@example.invalid", "Shared A")
    _seed_org(mt_client, org_a, cards=1)
    identity_b, _, csrf_b = _register_http(mt_client, "shared-b@example.invalid", "Shared B")
    _add_member(mt_client, org_a, identity_b["user"]["id"], "member")

    read = mt_client.get(f"/api/v1/orgs/{org_a}/reset-cards")
    assert read.status_code == 200, read.text
    assert read.json()["available"] == 1
    assert "code" not in read.json()["cards"][0]  # 明文口令不可回读

    use = mt_client.post(f"/api/v1/orgs/{org_a}/reset-cards/use", headers=csrf_b)
    assert use.status_code == 403, use.text
    assert use.json()["code"] == "RBAC_FORBIDDEN"
    assert _card_status(mt_client, org_a) == "issued"  # member 越权用卡未生效


# --- 计量不变量（直驱生产函数 + 事务回滚） -----------------------------------

def test_star_debit_below_zero_is_409_and_rolls_back_ledger(db):
    org = register(db, "star-neg@example.invalid", "Star Neg")["org"]["id"]
    with db.transaction() as connection:
        rewards.apply(connection, org_id=org, delta=10, kind="admin", reason="seed",
                      source_id="seed", actor_type="admin", actor_id="t")
    with pytest.raises(ApiError) as caught:
        with db.transaction() as connection:
            rewards.apply(connection, org_id=org, delta=-20, kind="spend", reason="over",
                          source_id="over-1", actor_type="user", actor_id="u")
    assert caught.value.status_code == 409
    assert caught.value.code == "STAR_BALANCE_INSUFFICIENT"
    with db.connection() as connection:
        balance = connection.execute("SELECT balance FROM mt_star_balances WHERE org_id=?", (org,)).fetchone()["balance"]
        leaked = connection.execute(
            "SELECT COUNT(*) AS n FROM mt_star_ledger WHERE org_id=? AND source_id='over-1'", (org,)
        ).fetchone()["n"]
    assert balance == 10
    assert leaked == 0  # 失败扣减不得留下账本流水


def test_star_apply_rejects_zero_delta_and_unknown_org(db):
    org = register(db, "star-zero@example.invalid", "Star Zero")["org"]["id"]
    with pytest.raises(ApiError) as zero:
        with db.transaction() as connection:
            rewards.apply(connection, org_id=org, delta=0, kind="admin", reason="z",
                          source_id="z", actor_type="admin", actor_id="t")
    assert zero.value.status_code == 422
    assert zero.value.code == "STAR_DELTA_INVALID"
    with pytest.raises(ApiError) as unknown:
        with db.transaction() as connection:
            rewards.apply(connection, org_id="ghost-org", delta=5, kind="admin", reason="g",
                          source_id="g", actor_type="admin", actor_id="t")
    assert unknown.value.status_code == 404
    assert unknown.value.code == "ORG_NOT_FOUND"


def test_star_apply_is_idempotent_per_source(db):
    org = register(db, "star-idem@example.invalid", "Star Idem")["org"]["id"]
    with db.transaction() as connection:
        first = rewards.apply(connection, org_id=org, delta=30, kind="plan", reason="p",
                              source_id="order-1", actor_type="system", actor_id="pay")
    assert first["duplicate"] is False
    assert first["balance"] == 30
    with db.transaction() as connection:
        again = rewards.apply(connection, org_id=org, delta=30, kind="plan", reason="p",
                              source_id="order-1", actor_type="system", actor_id="pay")
    assert again["duplicate"] is True
    assert again["delta"] == 0
    assert again["balance"] == 30
    with db.connection() as connection:
        count = connection.execute("SELECT COUNT(*) AS n FROM mt_star_ledger WHERE org_id=?", (org,)).fetchone()["n"]
        balance = connection.execute("SELECT balance FROM mt_star_balances WHERE org_id=?", (org,)).fetchone()["balance"]
    assert count == 1
    assert balance == 30


def test_redeem_card_nothing_to_reset_then_double_use(db):
    org = register(db, "redeem-double@example.invalid", "Redeem Double")["org"]["id"]
    with db.transaction() as connection:
        cards = rewards.issue_cards(connection, org_id=org, count=1, reason="r", actor="t")
    code = cards[0]["code"]

    with pytest.raises(ApiError) as nothing:
        with db.transaction() as connection:
            rewards.redeem_card(connection, org_id=org, code=code, user_id="u")
    assert nothing.value.status_code == 409
    assert nothing.value.code == "RESET_CARD_NOTHING_TO_RESET"

    at = now_ms()
    with db.transaction() as connection:
        connection.execute(
            """INSERT INTO mt_quota_balances
            (org_id,unit,period_start_ms,period_end_ms,granted,consumed,soft_limit,hard_limit,overage_policy,updated_at_ms)
            VALUES (?,?,?,?,?,?,?,?,?,?)""",
            (org, "token", at - 1000, at + 100_000, 10, 5, 10, 10, "reject", at),
        )
    with db.transaction() as connection:
        result = rewards.redeem_card(connection, org_id=org, code=code, user_id="u")
    assert result["reset"] == [{"unit": "token", "restored": 5}]

    with pytest.raises(ApiError) as double:
        with db.transaction() as connection:
            rewards.redeem_card(connection, org_id=org, code=code, user_id="u")
    assert double.value.status_code == 409
    assert double.value.code == "RESET_CARD_NOT_USABLE"

    with db.connection() as connection:
        # 注册试用已在当期建了一行余额（300_000/0）；这里断言的是手工插的那行
        # （period_start_ms=at-1000），必须按周期过滤，不能无条件取第一行。
        quota = connection.execute(
            "SELECT granted,consumed FROM mt_quota_balances WHERE org_id=? AND unit='token' AND period_start_ms=?",
            (org, at - 1000),
        ).fetchone()
        status = connection.execute("SELECT status FROM mt_reset_cards WHERE org_id=?", (org,)).fetchone()["status"]
    assert (quota["granted"], quota["consumed"]) == (15, 5)  # granted+=consumed，历史 consumed 保留
    assert status == "redeemed"


def test_redeem_expired_card_is_409(db):
    org = register(db, "redeem-expired@example.invalid", "Redeem Expired")["org"]["id"]
    at = now_ms()
    with db.transaction() as connection:
        cards = rewards.issue_cards(connection, org_id=org, count=1, reason="r", actor="t", expires_at_ms=at - 1000)
    with pytest.raises(ApiError) as expired:
        with db.transaction() as connection:
            rewards.redeem_card(connection, org_id=org, code=cards[0]["code"], user_id="u", at_ms=at)
    assert expired.value.status_code == 409
    assert expired.value.code == "RESET_CARD_EXPIRED"
    with db.connection() as connection:
        status = connection.execute("SELECT status FROM mt_reset_cards WHERE org_id=?", (org,)).fetchone()["status"]
    assert status == "issued"  # 过期兑付失败，卡未被标记使用