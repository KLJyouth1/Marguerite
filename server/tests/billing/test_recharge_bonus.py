# Tests for app.billing.recharge_bonus (bridge 65fcadec). Stdlib asserts only; no pytest import.
from __future__ import annotations

import sqlite3

from app.billing import recharge_bonus
from app.errors import ApiError
from app.multitenant.util import now_ms

AT = 1_700_000_000_000


def _connection():
    connection = sqlite3.connect(":memory:")
    connection.row_factory = sqlite3.Row
    connection.executescript(
        """
        CREATE TABLE mt_orgs(id TEXT PRIMARY KEY);
        CREATE TABLE mt_recharge_bonuses(
            id TEXT PRIMARY KEY, name TEXT, min_amount_minor INTEGER,
            bonus_stars INTEGER, bonus_cards INTEGER, stackable INTEGER,
            per_user_limit INTEGER, priority INTEGER, active INTEGER,
            starts_at_ms INTEGER, ends_at_ms INTEGER);
        CREATE TABLE mt_recharge_bonus_redemptions(
            id TEXT, bonus_id TEXT, org_id TEXT, user_id TEXT,
            amount_minor INTEGER, bonus_stars INTEGER, bonus_cards INTEGER,
            source_id TEXT, created_at_ms INTEGER,
            UNIQUE(bonus_id, org_id, source_id));
        CREATE TABLE mt_star_ledger(
            id TEXT, org_id TEXT, delta INTEGER, kind TEXT, reason TEXT,
            source_id TEXT, actor_type TEXT, actor_id TEXT, created_at_ms INTEGER,
            UNIQUE(org_id, kind, source_id));
        CREATE TABLE mt_star_balances(
            org_id TEXT PRIMARY KEY, balance INTEGER, updated_at_ms INTEGER);
        CREATE TABLE mt_reset_cards(
            id TEXT, org_id TEXT, code_hash TEXT, code_hint TEXT, status TEXT,
            source TEXT, source_id TEXT, source_index INTEGER, reason TEXT,
            created_by TEXT, created_at_ms INTEGER, expires_at_ms INTEGER,
            redeemed_at_ms INTEGER, redeemed_by TEXT);
        CREATE TABLE mt_audit_log(
            id TEXT, org_id TEXT, actor_type TEXT, actor_id TEXT, action TEXT,
            object_type TEXT, object_id TEXT, request_id TEXT,
            before_json TEXT, after_json TEXT, result TEXT, created_at_ms INTEGER);
        """
    )
    connection.execute("INSERT INTO mt_orgs(id) VALUES('org-1')")
    return connection


def _add_rule(connection, rule_id="rule-1", **overrides):
    rule = {
        "id": rule_id, "name": "充100送10星", "min_amount_minor": 10000,
        "bonus_stars": 10, "bonus_cards": 0, "stackable": 0,
        "per_user_limit": 0, "priority": 0, "active": 1,
        "starts_at_ms": AT - 10_000, "ends_at_ms": AT + 100_000,
    }
    rule.update(overrides)
    connection.execute(
        """INSERT INTO mt_recharge_bonuses
        (id,name,min_amount_minor,bonus_stars,bonus_cards,stackable,
         per_user_limit,priority,active,starts_at_ms,ends_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?)""",
        (rule["id"], rule["name"], rule["min_amount_minor"], rule["bonus_stars"],
         rule["bonus_cards"], rule["stackable"], rule["per_user_limit"],
         rule["priority"], rule["active"], rule["starts_at_ms"], rule["ends_at_ms"]),
    )
    return rule


def _add_redemption(connection, rule_id="rule-1", created_at_ms=AT, source_id="src-1"):
    connection.execute(
        """INSERT INTO mt_recharge_bonus_redemptions
        (id,bonus_id,org_id,user_id,amount_minor,bonus_stars,bonus_cards,
         source_id,created_at_ms) VALUES(?,?,?,?,?,?,?,?,?)""",
        (f"rbr-{source_id}", rule_id, "org-1", "user-1", 10000, 10, 0, source_id, created_at_ms),
    )


def _star_balance(connection, org_id="org-1"):
    row = connection.execute(
        "SELECT balance FROM mt_star_balances WHERE org_id=?", (org_id,)
    ).fetchone()
    return int(row["balance"]) if row is not None else 0


def _count(connection, table, where="", params=()):
    row = connection.execute(
        f"SELECT COUNT(*) AS n FROM {table} {where}", params
    ).fetchone()
    return int(row["n"])


def test_select_rules_no_rules_returns_empty():
    connection = _connection()
    assert recharge_bonus.select_rules(connection, org_id="org-1", amount_minor=10000, at_ms=AT) == []


def test_select_rules_ignores_inactive_below_min_and_ended():
    connection = _connection()
    _add_rule(connection, "rule-off", active=0)
    _add_rule(connection, "rule-high", min_amount_minor=99999)
    _add_rule(connection, "rule-ended", ends_at_ms=AT - 1)
    _add_rule(connection, "rule-ok", min_amount_minor=5000)
    rules = recharge_bonus.select_rules(connection, org_id="org-1", amount_minor=10000, at_ms=AT)
    assert [row["id"] for row in rules] == ["rule-ok"]


def test_select_rules_window_start_boundary_included():
    connection = _connection()
    _add_rule(connection, "rule-1", starts_at_ms=AT)
    rules = recharge_bonus.select_rules(connection, org_id="org-1", amount_minor=10000, at_ms=AT)
    assert [row["id"] for row in rules] == ["rule-1"]


def test_select_rules_window_end_boundary_excluded():
    connection = _connection()
    _add_rule(connection, "rule-1", ends_at_ms=AT)
    rules = recharge_bonus.select_rules(connection, org_id="org-1", amount_minor=10000, at_ms=AT)
    assert rules == []


def test_select_rules_amount_equal_to_minimum_matches():
    connection = _connection()
    _add_rule(connection, "rule-1", min_amount_minor=10000)
    rules = recharge_bonus.select_rules(connection, org_id="org-1", amount_minor=10000, at_ms=AT)
    assert [row["id"] for row in rules] == ["rule-1"]
    assert recharge_bonus.select_rules(connection, org_id="org-1", amount_minor=9999, at_ms=AT) == []


def test_select_rules_non_stackable_best_only():
    connection = _connection()
    _add_rule(connection, "rule-big", min_amount_minor=10000, bonus_stars=50, stackable=0)
    _add_rule(connection, "rule-mid", min_amount_minor=5000, bonus_stars=20, stackable=1)
    _add_rule(connection, "rule-small", min_amount_minor=1000, bonus_stars=5, stackable=1)
    rules = recharge_bonus.select_rules(connection, org_id="org-1", amount_minor=10000, at_ms=AT)
    assert [row["id"] for row in rules] == ["rule-big"]


def test_select_rules_non_stackable_tie_breaks_by_priority_then_id():
    connection = _connection()
    _add_rule(connection, "rule-b", min_amount_minor=5000, priority=1)
    _add_rule(connection, "rule-a", min_amount_minor=5000, priority=1)
    _add_rule(connection, "rule-low", min_amount_minor=5000, priority=0)
    rules = recharge_bonus.select_rules(connection, org_id="org-1", amount_minor=10000, at_ms=AT)
    assert [row["id"] for row in rules] == ["rule-a"]


def test_select_rules_stackable_best_returns_only_stackable():
    connection = _connection()
    _add_rule(connection, "rule-big", min_amount_minor=10000, bonus_stars=50, stackable=1)
    _add_rule(connection, "rule-mid", min_amount_minor=5000, bonus_stars=20, stackable=1)
    _add_rule(connection, "rule-small", min_amount_minor=1000, bonus_stars=5, stackable=0)
    rules = recharge_bonus.select_rules(connection, org_id="org-1", amount_minor=10000, at_ms=AT)
    assert [row["id"] for row in rules] == ["rule-big", "rule-mid"]


def test_select_rules_per_user_limit_reached_excluded():
    connection = _connection()
    _add_rule(connection, "rule-1", per_user_limit=1)
    _add_redemption(connection, "rule-1", created_at_ms=AT)
    assert recharge_bonus.select_rules(connection, org_id="org-1", amount_minor=10000, at_ms=AT) == []


def test_select_rules_per_user_limit_not_reached_and_outside_window_not_counted():
    connection = _connection()
    _add_rule(connection, "rule-1", per_user_limit=2)
    _add_redemption(connection, "rule-1", created_at_ms=AT - 20_000, source_id="src-old")
    rules = recharge_bonus.select_rules(connection, org_id="org-1", amount_minor=10000, at_ms=AT)
    assert [row["id"] for row in rules] == ["rule-1"]
    _add_redemption(connection, "rule-1", created_at_ms=AT, source_id="src-1")
    rules = recharge_bonus.select_rules(connection, org_id="org-1", amount_minor=10000, at_ms=AT)
    assert [row["id"] for row in rules] == ["rule-1"]


def test_apply_no_rule_returns_empty_result():
    connection = _connection()
    result = recharge_bonus.apply(
        connection, org_id="org-1", user_id="user-1",
        amount_minor=100, source_key="pay-1", at_ms=AT,
    )
    assert result == {"rule": None, "stars": 0, "cards": 0, "rules": [], "stacked": False}


def test_apply_stars_only_grants_balance_and_ledger():
    connection = _connection()
    _add_rule(connection, "rule-1", bonus_stars=10, bonus_cards=0)
    result = recharge_bonus.apply(
        connection, org_id="org-1", user_id="user-1",
        amount_minor=10000, source_key="pay-1", at_ms=AT,
    )
    assert result["stars"] == 10
    assert result["cards"] == 0
    assert result["stacked"] is False
    assert result["rule"] == "充100送10星"
    assert result["rules"] == [{
        "id": "rule-1", "name": "充100送10星", "min_amount_minor": 10000,
        "stars": 10, "cards": 0, "stackable": False, "per_user_limit": 0,
    }]
    assert _star_balance(connection) == 10
    assert _count(connection, "mt_star_ledger") == 1
    assert _count(connection, "mt_recharge_bonus_redemptions") == 1
    assert _count(connection, "mt_reset_cards") == 0


def test_apply_cards_only_issues_cards():
    connection = _connection()
    _add_rule(connection, "rule-1", bonus_stars=0, bonus_cards=2)
    result = recharge_bonus.apply(
        connection, org_id="org-1", user_id="user-1",
        amount_minor=10000, source_key="pay-1", at_ms=AT,
    )
    assert result["stars"] == 0
    assert result["cards"] == 2
    assert result["rule"] == "充100送10星"
    assert _star_balance(connection) == 0
    assert _count(connection, "mt_star_ledger") == 0
    assert _count(connection, "mt_reset_cards") == 2
    row = connection.execute(
        "SELECT status, source, source_id FROM mt_reset_cards LIMIT 1"
    ).fetchone()
    assert row["status"] == "issued"
    assert row["source"] == "recharge"
    assert row["source_id"] == "recharge:pay-1:rule-1"


def test_apply_stars_and_cards_both():
    connection = _connection()
    _add_rule(connection, "rule-1", bonus_stars=10, bonus_cards=1)
    result = recharge_bonus.apply(
        connection, org_id="org-1", user_id="user-1",
        amount_minor=10000, source_key="pay-1", at_ms=AT,
    )
    assert (result["stars"], result["cards"]) == (10, 1)
    assert _star_balance(connection) == 10
    assert _count(connection, "mt_reset_cards") == 1
    assert _count(connection, "mt_recharge_bonus_redemptions") == 1


def test_apply_stacked_rules_sum_and_flag():
    connection = _connection()
    _add_rule(connection, "rule-big", name="大额送", min_amount_minor=10000,
              bonus_stars=50, bonus_cards=1, stackable=1)
    _add_rule(connection, "rule-mid", name="中额送", min_amount_minor=5000,
              bonus_stars=20, bonus_cards=0, stackable=1)
    result = recharge_bonus.apply(
        connection, org_id="org-1", user_id="user-1",
        amount_minor=10000, source_key="pay-1", at_ms=AT,
    )
    assert result["stacked"] is True
    assert result["rule"] == "大额送 + 中额送"
    assert (result["stars"], result["cards"]) == (70, 1)
    assert len(result["rules"]) == 2
    assert _star_balance(connection) == 70
    assert _count(connection, "mt_recharge_bonus_redemptions") == 2


def test_apply_replay_same_source_key_grants_once():
    connection = _connection()
    _add_rule(connection, "rule-1", bonus_stars=10, bonus_cards=1)
    first = recharge_bonus.apply(
        connection, org_id="org-1", user_id="user-1",
        amount_minor=10000, source_key="pay-1", at_ms=AT,
    )
    assert first["stars"] == 10
    second = recharge_bonus.apply(
        connection, org_id="org-1", user_id="user-1",
        amount_minor=10000, source_key="pay-1", at_ms=AT,
    )
    assert second == {"rule": None, "stars": 0, "cards": 0, "rules": [], "stacked": False}
    assert _star_balance(connection) == 10
    assert _count(connection, "mt_recharge_bonus_redemptions") == 1
    assert _count(connection, "mt_reset_cards") == 1


def test_apply_different_source_key_grants_again():
    connection = _connection()
    _add_rule(connection, "rule-1", bonus_stars=10, bonus_cards=0)
    recharge_bonus.apply(
        connection, org_id="org-1", user_id="user-1",
        amount_minor=10000, source_key="pay-1", at_ms=AT,
    )
    second = recharge_bonus.apply(
        connection, org_id="org-1", user_id="user-1",
        amount_minor=10000, source_key="pay-2", at_ms=AT,
    )
    assert second["stars"] == 10
    assert _star_balance(connection) == 20
    assert _count(connection, "mt_recharge_bonus_redemptions") == 2


def test_apply_per_user_limit_blocks_grant():
    connection = _connection()
    _add_rule(connection, "rule-1", bonus_stars=10, per_user_limit=1)
    _add_redemption(connection, "rule-1", created_at_ms=AT, source_id="src-earlier")
    result = recharge_bonus.apply(
        connection, org_id="org-1", user_id="user-1",
        amount_minor=10000, source_key="pay-1", at_ms=AT,
    )
    assert result == {"rule": None, "stars": 0, "cards": 0, "rules": [], "stacked": False}
    assert _star_balance(connection) == 0


def test_apply_zero_value_rule_records_redemption_without_rewards():
    connection = _connection()
    _add_rule(connection, "rule-1", bonus_stars=0, bonus_cards=0)
    result = recharge_bonus.apply(
        connection, org_id="org-1", user_id="user-1",
        amount_minor=10000, source_key="pay-1", at_ms=AT,
    )
    assert result["rule"] == "充100送10星"
    assert (result["stars"], result["cards"]) == (0, 0)
    assert result["stacked"] is False
    assert len(result["rules"]) == 1
    assert _count(connection, "mt_recharge_bonus_redemptions") == 1
    assert _count(connection, "mt_star_ledger") == 0
    assert _count(connection, "mt_reset_cards") == 0


def test_apply_missing_org_raises_from_rewards():
    connection = _connection()
    _add_rule(connection, "rule-1", bonus_stars=10, bonus_cards=0)
    try:
        recharge_bonus.apply(
            connection, org_id="org-missing", user_id="user-1",
            amount_minor=10000, source_key="pay-1", at_ms=AT,
        )
    except ApiError as err:
        assert err.status_code == 404
        assert err.code == "ORG_NOT_FOUND"
    else:
        assert False, "expected ApiError for missing org"


def test_apply_uses_current_time_when_at_ms_none():
    connection = _connection()
    now = now_ms()
    _add_rule(connection, "rule-1", bonus_stars=10, bonus_cards=0,
              starts_at_ms=now - 10_000, ends_at_ms=now + 100_000)
    result = recharge_bonus.apply(
        connection, org_id="org-1", user_id="user-1",
        amount_minor=10000, source_key="pay-now",
    )
    assert result["stars"] == 10
    assert _star_balance(connection) == 10
