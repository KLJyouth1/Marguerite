"""组织创建配额接线：注册即授 30 天试用（P3 决定 2 的配套接线）。

覆盖：
① 注册 → 试用行 active + 权益行 active + $0 试用订单 paid + 当期余额
  granted=300000 + _LiveMetering.read_balance 非空；
② 结算 consume 能走通（ensure_period 找到权益），且立即授额后
  ensure_period 不双倍授额（同一 source_id 账本唯一键去重）；
③ 额度耗尽 → consume 报 QUOTA_EXCEEDED（reject 策略），且过期后
  ensure_period 报 QUOTA_NOT_CONFIGURED；
④ expire_due 到期关闭试用并回收未用额度；
⑤ 计划行 ensure 幂等（重复注册不同组织不重复插计划行）；
⑥ 试用订单不触发 referral 奖励，且不占用“首笔付费”名额——被推荐组织
  后续第一次真付费时推荐人仍能拿到奖励。

跑法：``python -m pytest tests/multitenant/test_org_trial_quota.py -q``
"""
from __future__ import annotations

import pytest

from app.billing import referrals, trials
from app.errors import ApiError
from app.multitenant.payments import PaymentService, SandboxProvider
from app.multitenant.quota import QuotaService, period_bounds
from app.relay import _LiveMetering

from .conftest import PASSWORD, register

SECRET = "test-sandbox-secret"
DAY_MS = 24 * 60 * 60 * 1000


def _register_with_referral(db, email: str, referral_code: str):
    """带推荐码注册（conftest.register 的翻版，只多一个 referral_code 参数）。"""
    from app.ecosystem.service import current_agreements
    from app.multitenant.auth import AuthService

    with db.connection() as connection:
        agreements = [
            {"code": item["code"], "version": item["version"]}
            for item in current_agreements(connection, "register")
        ]
    return AuthService(db, privacy_salt="test-privacy-salt", mail_mode="sandbox").register(
        email=email,
        password=PASSWORD,
        org_name="Org",
        device_name="pytest",
        client_ip="127.0.0.1",
        base_url="http://127.0.0.1",
        referral_code=referral_code,
        agreements=agreements,
    )


def test_register_grants_trial_entitlement_order_and_balance(db):
    identity = register(db, "trial1@example.invalid")
    org_id, user_id = identity["org"]["id"], identity["user"]["id"]
    assert identity["trial"]["trial"]["plan_code"] == "trial"
    with db.connection() as connection:
        trial = connection.execute("SELECT * FROM mt_trials WHERE org_id=?", (org_id,)).fetchone()
        assert trial["status"] == "active"
        assert trial["days"] == 30
        assert trial["granted_by"] == "system:register"
        assert trial["ends_at_ms"] - trial["starts_at_ms"] == 30 * DAY_MS
        order = connection.execute("SELECT * FROM mt_orders WHERE org_id=?", (org_id,)).fetchone()
        assert order["status"] == "paid"
        assert order["plan_code"] == "trial"
        assert order["amount_minor"] == 0 and order["payable_minor"] == 0
        assert order["provider"] == "sandbox"
        assert order["trial_id"] == trial["id"]
        assert order["paid_at_ms"] is not None
        entitlement = connection.execute(
            "SELECT * FROM mt_entitlements WHERE org_id=?", (org_id,)).fetchone()
        assert entitlement["status"] == "active"
        assert entitlement["source_order_id"] == order["id"]
        assert entitlement["ends_at_ms"] == trial["ends_at_ms"]
        balance = connection.execute(
            "SELECT * FROM mt_quota_balances WHERE org_id=? AND unit='token'", (org_id,)).fetchone()
        assert balance is not None
        assert balance["granted"] == 300_000 and balance["consumed"] == 0
        assert balance["hard_limit"] == 300_000 and balance["overage_policy"] == "reject"
        feature_keys = [
            row[0] for row in connection.execute(
                "SELECT feature_key FROM mt_feature_grants WHERE subject_id=? AND source_type='trial' AND status='active'",
                (org_id,)).fetchall()
        ]
        assert feature_keys == ["workbench.chat"]
    # P3 决定 2 的预检读的就是这里：当期余额行必须已存在，否则读到 None 即拦截。
    live = _LiveMetering(db, org_id, user_id).read_balance(org_id)
    assert live is not None
    assert live["granted"] == 300_000 and live["consumed"] == 0


def test_settle_consume_uses_trial_and_grant_is_not_doubled(db):
    identity = register(db, "trial2@example.invalid")
    org_id, user_id = identity["org"]["id"], identity["user"]["id"]
    result = QuotaService(db).consume(user_id, org_id, "token", 1_000, "usage-1")
    assert result["effect"] == "allow" and result["billed"] is True
    with db.connection() as connection:
        order_id = identity["trial"]["order"]["id"]
        start, _ = period_bounds("month", identity["trial"]["trial"]["starts_at_ms"])
        grant = connection.execute(
            """SELECT COUNT(*) AS n, COALESCE(SUM(granted_delta),0) AS total FROM mt_quota_ledger
            WHERE org_id=? AND unit='token' AND reason='grant' AND source_type='period' AND source_id=?""",
            (org_id, f"{order_id}:{start}"),
        ).fetchone()
        # 立即授额（注册时）与结算授额（ensure_period）用同一 source_id，
        # 账本唯一键去重后只能留下一行 300_000。
        assert (grant["n"], grant["total"]) == (1, 300_000)
        balance = connection.execute(
            "SELECT granted,consumed FROM mt_quota_balances WHERE org_id=? AND unit='token'",
            (org_id,)).fetchone()
        assert tuple(balance) == (300_000, 1_000)


def test_quota_exhausted_rejects_and_expired_trial_blocks_settle(db):
    identity = register(db, "trial3@example.invalid")
    org_id, user_id = identity["org"]["id"], identity["user"]["id"]
    service = QuotaService(db)
    full = service.consume(user_id, org_id, "token", 300_000, "usage-full")
    assert full["effect"] == "allow" and full["consumed"] == 300_000
    with pytest.raises(ApiError) as excinfo:
        service.consume(user_id, org_id, "token", 1, "usage-over")
    assert excinfo.value.code == "QUOTA_EXCEEDED"
    ends = identity["trial"]["trial"]["ends_at_ms"]
    with db.transaction() as connection:
        expired = trials.expire_due(connection, at_ms=ends + 1)
    assert len(expired) == 1 and expired[0]["trial"]["status"] == "expired"
    with pytest.raises(ApiError) as excinfo:
        service.consume(user_id, org_id, "token", 1, "usage-after-expiry", now_ms=ends + 2)
    assert excinfo.value.code == "QUOTA_NOT_CONFIGURED"


def test_expire_due_reclaims_unused_quota(db):
    identity = register(db, "trial4@example.invalid")
    org_id, user_id = identity["org"]["id"], identity["user"]["id"]
    QuotaService(db).consume(user_id, org_id, "token", 50_000, "usage-part")
    ends = identity["trial"]["trial"]["ends_at_ms"]
    with db.transaction() as connection:
        expired = trials.expire_due(connection, at_ms=ends + 1)
    assert expired[0]["trial"]["status"] == "expired"
    assert expired[0]["quota_revoked"]["token"] == 250_000
    with db.connection() as connection:
        balance = connection.execute(
            "SELECT granted,consumed FROM mt_quota_balances WHERE org_id=? AND unit='token'",
            (org_id,)).fetchone()
        # 只回收未用额度：已消耗的 50_000 留在账上，granted 不得小于 consumed。
        assert tuple(balance) == (50_000, 50_000)
        grant_statuses = [
            row[0] for row in connection.execute(
                "SELECT status FROM mt_feature_grants WHERE subject_id=? AND source_type='trial'",
                (org_id,)).fetchall()
        ]
        assert grant_statuses and all(status == "revoked" for status in grant_statuses)


def test_trial_plan_seed_is_idempotent(db):
    register(db, "trial5a@example.invalid")
    register(db, "trial5b@example.invalid")
    with db.connection() as connection:
        rows = connection.execute("SELECT * FROM mt_plans WHERE code='trial'").fetchall()
        assert len(rows) == 1
        row = rows[0]
        assert (row["version"], row["token_quota"], row["price_minor"]) == (1, 300_000, 0)
        assert row["tier_id"] is None
        assert row["features_json"] == '["workbench.chat"]'
    with db.transaction() as connection:
        again = trials.ensure_trial_plan(connection)
    assert again["code"] == "trial"
    with db.connection() as connection:
        assert connection.execute(
            "SELECT COUNT(*) FROM mt_plans WHERE code='trial'").fetchone()[0] == 1


def test_stacked_trial_and_purchase_caps_cover_total_grant(db):
    """试用与购买同月叠加时，上限必须覆盖总额度。

    回归：余额行先由注册试用建行（hard_limit=300_000），购买只加 granted
    不抬上限的话，3_300_000 的额度只能消费 300_000。修复后 ensure_period
    与 grant_plan 都把上限对齐到总额度（soft 2_700_000 / hard 3_300_000）。
    """
    identity = register(db, "trial7@example.invalid")
    org_id, user_id = identity["org"]["id"], identity["user"]["id"]
    order = PaymentService(db, sandbox_secret=SECRET).create_order(
        user_id=user_id, org_id=org_id,
        plan_code="cloud_starter", provider="sandbox", idempotency_key="trial7-first-paid",
        base_url="http://127.0.0.1",
    )
    headers, body = SandboxProvider(SECRET).callback(order, "trial7-paid", "paid")
    PaymentService(db, sandbox_secret=SECRET).process_callback("sandbox", headers, body)
    service = QuotaService(db)
    first = service.consume(user_id, org_id, "token", 3_000_000, "usage-stack-1")
    assert first["effect"] == "allow"
    assert first["hard_limit"] == 3_300_000 and first["soft_limit"] == 2_700_000
    rest = service.consume(user_id, org_id, "token", 300_000, "usage-stack-2")
    assert rest["effect"] == "allow" and rest["consumed"] == 3_300_000
    with pytest.raises(ApiError) as excinfo:
        service.consume(user_id, org_id, "token", 1, "usage-stack-3")
    assert excinfo.value.code == "QUOTA_EXCEEDED"


def test_trial_order_does_not_consume_first_paid_referral(db):
    referrer = register(db, "referrer@example.invalid")
    with db.connection() as connection:
        code = referrals.code_for_org(connection, referrer["org"]["id"])
    invitee = _register_with_referral(db, "invitee@example.invalid", referral_code=code)
    invitee_org_id = invitee["org"]["id"]
    with db.connection() as connection:
        referral = connection.execute(
            "SELECT * FROM mt_referrals WHERE invitee_org_id=?", (invitee_org_id,)).fetchone()
        assert referral is not None and referral["status"] == "pending"
        # 试用订单本身不触发奖励：推荐人账上没有任何推荐奖励分录。
        reward_rows = connection.execute(
            "SELECT COUNT(*) FROM mt_ledger_entries WHERE reason='referral_reward' AND source_id=?",
            (referral["id"],)).fetchone()[0]
        assert reward_rows == 0
    # 被推荐组织第一次真付费：试用 $0 订单不得占用“首笔付费”名额。
    order = PaymentService(db, sandbox_secret=SECRET).create_order(
        user_id=invitee["user"]["id"], org_id=invitee_org_id,
        plan_code="cloud_starter", provider="sandbox", idempotency_key="invitee-first-paid",
        base_url="http://127.0.0.1",
    )
    headers, body = SandboxProvider(SECRET).callback(order, "grant-paid", "paid")
    PaymentService(db, sandbox_secret=SECRET).process_callback("sandbox", headers, body)
    with db.connection() as connection:
        referral = connection.execute(
            "SELECT * FROM mt_referrals WHERE invitee_org_id=?", (invitee_org_id,)).fetchone()
        assert referral["status"] == "rewarded"
        assert referral["rewarded_at_ms"] is not None
        # 推荐奖励是借贷双记：营销费用借方 + 推荐人组织贷方，共两行分录。
        reward_rows = connection.execute(
            "SELECT org_id,direction,amount_minor FROM mt_ledger_entries WHERE reason='referral_reward' AND source_id=?",
            (referral["id"],)).fetchall()
        assert len(reward_rows) == 2
        credit = [row for row in reward_rows if row["direction"] == "credit"]
        assert len(credit) == 1
        assert credit[0]["org_id"] == referrer["org"]["id"]
        assert credit[0]["amount_minor"] == referral["reward_minor"]
