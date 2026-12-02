# Tests for app.billing.accounts (bridge 65fcadec). Stdlib asserts only; no pytest import.
from __future__ import annotations

import sqlite3

from app.billing import accounts
from app.errors import ApiError

AT = 1_700_000_000_000
ORG = "o1"


def new_conn():
    conn = sqlite3.connect(":memory:")
    conn.row_factory = sqlite3.Row
    conn.execute(
        "CREATE TABLE mt_orgs (id TEXT PRIMARY KEY)"
    )
    conn.execute(
        """CREATE TABLE mt_accounts (
            id TEXT PRIMARY KEY, owner_type TEXT, org_id TEXT, code TEXT, name TEXT,
            currency TEXT, normal_side TEXT, balance_minor INTEGER,
            created_at_ms INTEGER, updated_at_ms INTEGER)"""
    )
    conn.execute(
        """CREATE TABLE mt_ledger_entries (
            id TEXT PRIMARY KEY, entry_group TEXT, account_id TEXT, org_id TEXT,
            direction TEXT, amount_minor INTEGER, currency TEXT, reason TEXT,
            source_type TEXT, source_id TEXT, idempotency_key TEXT,
            balance_after_minor INTEGER, actor_type TEXT, actor_id TEXT,
            memo TEXT, created_at_ms INTEGER)"""
    )
    conn.execute("INSERT INTO mt_orgs(id) VALUES(?)", (ORG,))
    return conn


def balance(conn, account_id):
    row = conn.execute(
        "SELECT balance_minor FROM mt_accounts WHERE id=?", (account_id,)
    ).fetchone()
    return row["balance_minor"]


def expect_error(fn, status_code, code):
    try:
        fn()
    except ApiError as exc:
        assert exc.status_code == status_code, (exc.status_code, exc.code)
        assert exc.code == code, exc.code
    else:
        assert False, f"expected ApiError {status_code} {code}"


def test_org_and_platform_account_ids():
    assert accounts.org_account_id("o1") == "org:o1:CNY"
    assert accounts.org_account_id("o1", "USD") == "org:o1:USD"
    assert accounts.platform_account_id("cash") == "platform:cash"
    assert accounts.CURRENCY == "CNY"
    assert len(accounts.PLATFORM_ACCOUNTS) == 4


def test_ensure_platform_accounts_creates_four_and_idempotent():
    conn = new_conn()
    accounts.ensure_platform_accounts(conn, AT)
    rows = conn.execute("SELECT * FROM mt_accounts ORDER BY id").fetchall()
    assert [row["id"] for row in rows] == [
        "platform:cash", "platform:marketing_expense",
        "platform:refund_clearing", "platform:revenue",
    ]
    assert [row["normal_side"] for row in rows] == ["debit", "debit", "credit", "credit"]
    assert all(row["balance_minor"] == 0 for row in rows)
    assert all(row["owner_type"] == "platform" for row in rows)
    accounts.ensure_platform_accounts(conn, AT + 1)
    assert conn.execute("SELECT COUNT(*) AS n FROM mt_accounts").fetchone()["n"] == 4


def test_ensure_org_account_missing_org():
    conn = new_conn()
    expect_error(
        lambda: accounts.ensure_org_account(conn, "ghost", at_ms=AT),
        404, "ORG_NOT_FOUND",
    )


def test_ensure_org_account_creates_and_idempotent():
    conn = new_conn()
    row = accounts.ensure_org_account(conn, ORG, at_ms=AT)
    assert row["id"] == "org:o1:CNY"
    assert row["owner_type"] == "org"
    assert row["org_id"] == ORG
    assert row["code"] == "balance"
    assert row["normal_side"] == "credit"
    assert row["balance_minor"] == 0
    assert row["currency"] == "CNY"
    again = accounts.ensure_org_account(conn, ORG, at_ms=AT + 1)
    assert again["id"] == row["id"]
    assert conn.execute("SELECT COUNT(*) AS n FROM mt_accounts").fetchone()["n"] == 1


def test_topup_happy_path():
    conn = new_conn()
    result = accounts.topup(
        conn, org_id=ORG, amount_minor=5000, idempotency_key="k1",
        actor_type="admin", actor_id="u1", at_ms=AT,
    )
    assert result["duplicate"] is False
    assert result["entry_group"] == "topup:k1"
    assert len(result["entries"]) == 2
    assert result["balances"] == {"platform:cash": 5000, "org:o1:CNY": 5000}
    assert balance(conn, "platform:cash") == 5000
    assert balance(conn, "org:o1:CNY") == 5000
    entries = conn.execute("SELECT * FROM mt_ledger_entries").fetchall()
    assert {(row["account_id"], row["direction"]) for row in entries} == {
        ("platform:cash", "debit"), ("org:o1:CNY", "credit"),
    }
    assert all(row["balance_after_minor"] == 5000 for row in entries)
    assert all(row["reason"] == "topup" for row in entries)


def test_topup_duplicate_idempotent():
    conn = new_conn()
    first = accounts.topup(
        conn, org_id=ORG, amount_minor=5000, idempotency_key="k1",
        actor_type="admin", actor_id="u1", at_ms=AT,
    )
    second = accounts.topup(
        conn, org_id=ORG, amount_minor=5000, idempotency_key="k1",
        actor_type="admin", actor_id="u1", at_ms=AT + 1,
    )
    assert second["duplicate"] is True
    assert second["entry_group"] == "topup:k1"
    assert len(second["entries"]) == 2
    assert second["balances"] == {"platform:cash": 5000, "org:o1:CNY": 5000}
    assert first["entries"][0]["id"] == second["entries"][0]["id"]
    assert balance(conn, "org:o1:CNY") == 5000
    assert accounts.ledger_count(conn, ORG) == 1


def test_topup_invalid_amount():
    conn = new_conn()
    expect_error(
        lambda: accounts.topup(
            conn, org_id=ORG, amount_minor=0, idempotency_key="k0",
            actor_type="admin", actor_id="u1", at_ms=AT,
        ),
        422, "TOPUP_AMOUNT_INVALID",
    )
    expect_error(
        lambda: accounts.topup(
            conn, org_id=ORG, amount_minor=-100, idempotency_key="kneg",
            actor_type="admin", actor_id="u1", at_ms=AT,
        ),
        422, "TOPUP_AMOUNT_INVALID",
    )


def test_charge_happy_path():
    conn = new_conn()
    accounts.topup(conn, org_id=ORG, amount_minor=5000, idempotency_key="k1",
                   actor_type="admin", actor_id="u1", at_ms=AT)
    result = accounts.charge(
        conn, org_id=ORG, amount_minor=1200, idempotency_key="c1",
        source_type="order", source_id="ord-1",
        actor_type="system", actor_id="sys", at_ms=AT + 1,
    )
    assert result["duplicate"] is False
    assert result["balances"] == {"org:o1:CNY": 3800, "platform:revenue": 1200}
    assert balance(conn, "org:o1:CNY") == 3800
    assert balance(conn, "platform:revenue") == 1200


def test_charge_insufficient_balance():
    conn = new_conn()
    accounts.topup(conn, org_id=ORG, amount_minor=1000, idempotency_key="k1",
                   actor_type="admin", actor_id="u1", at_ms=AT)
    expect_error(
        lambda: accounts.charge(
            conn, org_id=ORG, amount_minor=1001, idempotency_key="c1",
            source_type="order", source_id="ord-1",
            actor_type="system", actor_id="sys", at_ms=AT + 1,
        ),
        409, "BALANCE_INSUFFICIENT",
    )
    assert balance(conn, "org:o1:CNY") == 1000
    assert balance(conn, "platform:revenue") == 0
    assert accounts.ledger_count(conn, ORG) == 1


def test_charge_invalid_amount():
    conn = new_conn()
    expect_error(
        lambda: accounts.charge(
            conn, org_id=ORG, amount_minor=0, idempotency_key="c0",
            source_type="order", source_id="ord-1",
            actor_type="system", actor_id="sys", at_ms=AT,
        ),
        422, "CHARGE_AMOUNT_INVALID",
    )


def test_refund_to_balance_happy_path():
    conn = new_conn()
    accounts.topup(conn, org_id=ORG, amount_minor=5000, idempotency_key="k1",
                   actor_type="admin", actor_id="u1", at_ms=AT)
    accounts.charge(conn, org_id=ORG, amount_minor=2000, idempotency_key="c1",
                    source_type="order", source_id="ord-1",
                    actor_type="system", actor_id="sys", at_ms=AT + 1)
    result = accounts.refund_to_balance(
        conn, org_id=ORG, amount_minor=800, idempotency_key="r1",
        source_type="order_refund", source_id="ord-1",
        actor_type="admin", actor_id="u1", at_ms=AT + 2,
    )
    assert result["balances"] == {"platform:revenue": 1200, "org:o1:CNY": 3800}
    assert balance(conn, "org:o1:CNY") == 3800


def test_refund_invalid_amount():
    conn = new_conn()
    expect_error(
        lambda: accounts.refund_to_balance(
            conn, org_id=ORG, amount_minor=-5, idempotency_key="r0",
            source_type="order_refund", source_id="ord-1",
            actor_type="admin", actor_id="u1", at_ms=AT,
        ),
        422, "REFUND_AMOUNT_INVALID",
    )


def test_adjust_positive_and_negative():
    conn = new_conn()
    accounts.topup(conn, org_id=ORG, amount_minor=5000, idempotency_key="k1",
                   actor_type="admin", actor_id="u1", at_ms=AT)
    up = accounts.adjust(
        conn, org_id=ORG, delta_minor=1000, idempotency_key="a1",
        reason="goodwill", actor_type="admin", actor_id="u1", at_ms=AT + 1,
    )
    assert up["balances"] == {"platform:marketing_expense": 1000, "org:o1:CNY": 6000}
    down = accounts.adjust(
        conn, org_id=ORG, delta_minor=-2000, idempotency_key="a2",
        reason="clawback", actor_type="admin", actor_id="u1", at_ms=AT + 2,
    )
    assert down["balances"] == {"org:o1:CNY": 4000, "platform:marketing_expense": -1000}
    assert balance(conn, "org:o1:CNY") == 4000


def test_adjust_zero():
    conn = new_conn()
    expect_error(
        lambda: accounts.adjust(
            conn, org_id=ORG, delta_minor=0, idempotency_key="a0",
            reason="noop", actor_type="admin", actor_id="u1", at_ms=AT,
        ),
        422, "ADJUST_AMOUNT_INVALID",
    )


def test_external_payment_and_refund():
    conn = new_conn()
    paid = accounts.external_payment(
        conn, org_id=ORG, amount_minor=3000, idempotency_key="p1",
        source_id="ord-9", actor_type="system", actor_id="sys", at_ms=AT,
    )
    assert paid["balances"] == {"platform:cash": 3000, "platform:revenue": 3000}
    entry = conn.execute(
        "SELECT memo FROM mt_ledger_entries WHERE entry_group='payment:p1' LIMIT 1"
    ).fetchone()
    assert entry["memo"] == "沙箱渠道实收"
    refunded = accounts.external_refund(
        conn, org_id=ORG, amount_minor=1000, idempotency_key="pr1",
        source_id="ord-9", actor_type="system", actor_id="sys", at_ms=AT + 1,
    )
    assert refunded["balances"] == {"platform:revenue": 2000, "platform:cash": 2000}
    entry = conn.execute(
        "SELECT memo FROM mt_ledger_entries WHERE entry_group='refund-external:pr1' LIMIT 1"
    ).fetchone()
    assert entry["memo"] == "沙箱渠道退款"


def test_external_payment_invalid_amount():
    conn = new_conn()
    expect_error(
        lambda: accounts.external_payment(
            conn, org_id=ORG, amount_minor=0, idempotency_key="p0",
            source_id="ord-9", actor_type="system", actor_id="sys", at_ms=AT,
        ),
        422, "PAYMENT_AMOUNT_INVALID",
    )
    expect_error(
        lambda: accounts.external_refund(
            conn, org_id=ORG, amount_minor=0, idempotency_key="pr0",
            source_id="ord-9", actor_type="system", actor_id="sys", at_ms=AT,
        ),
        422, "REFUND_AMOUNT_INVALID",
    )


def test_referral_reward_happy_and_duplicate():
    conn = new_conn()
    result = accounts.referral_reward(
        conn, org_id=ORG, amount_minor=700, referral_id="ref-1",
        actor_id="u1", at_ms=AT,
    )
    assert result["duplicate"] is False
    assert result["entry_group"] == "referral:ref-1"
    assert result["balances"] == {"platform:marketing_expense": 700, "org:o1:CNY": 700}
    again = accounts.referral_reward(
        conn, org_id=ORG, amount_minor=700, referral_id="ref-1",
        actor_id="u1", at_ms=AT + 1,
    )
    assert again["duplicate"] is True
    assert balance(conn, "org:o1:CNY") == 700
    expect_error(
        lambda: accounts.referral_reward(
            conn, org_id=ORG, amount_minor=0, referral_id="ref-2",
            actor_id="u1", at_ms=AT,
        ),
        422, "REWARD_AMOUNT_INVALID",
    )


def test_balance_of_creates_account():
    conn = new_conn()
    result = accounts.balance_of(conn, ORG)
    assert result == {
        "org_id": ORG, "currency": "CNY",
        "balance_minor": 0, "available_minor": 0,
    }
    accounts.topup(conn, org_id=ORG, amount_minor=2500, idempotency_key="k1",
                   actor_type="admin", actor_id="u1", at_ms=AT)
    assert accounts.balance_of(conn, ORG)["balance_minor"] == 2500


def test_post_validation_errors():
    conn = new_conn()
    accounts.ensure_platform_accounts(conn, AT)
    accounts.ensure_org_account(conn, ORG, at_ms=AT)
    base = dict(reason="test", source_type="manual", source_id="s1",
                actor_type="admin", actor_id="u1")
    expect_error(
        lambda: accounts.post(conn, entry_group="", idempotency_key="k", legs=[
            ("platform:cash", "debit", 100), ("org:o1:CNY", "credit", 100)], **base),
        422, "LEDGER_KEY_REQUIRED",
    )
    expect_error(
        lambda: accounts.post(conn, entry_group="g", idempotency_key="", legs=[
            ("platform:cash", "debit", 100), ("org:o1:CNY", "credit", 100)], **base),
        422, "LEDGER_KEY_REQUIRED",
    )
    expect_error(
        lambda: accounts.post(conn, entry_group="g", idempotency_key="k", legs=[], **base),
        422, "LEDGER_LEGS_REQUIRED",
    )
    expect_error(
        lambda: accounts.post(conn, entry_group="g", idempotency_key="k", legs=[
            ("platform:cash", "bogus", 100), ("org:o1:CNY", "credit", 100)], **base),
        422, "LEDGER_LEG_INVALID",
    )
    expect_error(
        lambda: accounts.post(conn, entry_group="g", idempotency_key="k", legs=[
            ("platform:cash", "debit", 0), ("org:o1:CNY", "credit", 0)], **base),
        422, "LEDGER_LEG_INVALID",
    )
    expect_error(
        lambda: accounts.post(conn, entry_group="g", idempotency_key="k", legs=[
            ("platform:cash", "debit", 100), ("org:o1:CNY", "credit", 50)], **base),
        500, "LEDGER_UNBALANCED",
    )


def test_post_idempotency_conflict():
    conn = new_conn()
    accounts.ensure_platform_accounts(conn, AT)
    accounts.ensure_org_account(conn, ORG, at_ms=AT)
    base = dict(reason="test", source_type="manual", source_id="s1",
                actor_type="admin", actor_id="u1", at_ms=AT)
    legs = [("platform:cash", "debit", 100), ("org:o1:CNY", "credit", 100)]
    accounts.post(conn, entry_group="g1", idempotency_key="k1", legs=legs, **base)
    expect_error(
        lambda: accounts.post(conn, entry_group="g1", idempotency_key="k1", legs=[
            ("platform:cash", "debit", 200), ("org:o1:CNY", "credit", 200)], **base),
        409, "LEDGER_IDEMPOTENCY_CONFLICT",
    )
    expect_error(
        lambda: accounts.post(conn, entry_group="g2", idempotency_key="k1", legs=legs, **base),
        409, "LEDGER_IDEMPOTENCY_CONFLICT",
    )


def test_post_account_not_found():
    conn = new_conn()
    accounts.ensure_platform_accounts(conn, AT)
    expect_error(
        lambda: accounts.post(
            conn, entry_group="g", idempotency_key="k",
            legs=[("platform:ghost", "debit", 100), ("platform:cash", "credit", 100)],
            reason="test", source_type="manual", source_id="s1",
            actor_type="admin", actor_id="u1", at_ms=AT),
        500, "ACCOUNT_NOT_FOUND",
    )


def test_ledger_order_limit_offset_and_count():
    conn = new_conn()
    accounts.topup(conn, org_id=ORG, amount_minor=5000, idempotency_key="k1",
                   actor_type="admin", actor_id="u1", at_ms=1000)
    accounts.charge(conn, org_id=ORG, amount_minor=1200, idempotency_key="c1",
                    source_type="order", source_id="ord-1",
                    actor_type="system", actor_id="sys", at_ms=2000)
    # Only the org-side leg of each entry group carries org_id, so 2 rows.
    assert accounts.ledger_count(conn, ORG) == 2
    rows = accounts.ledger(conn, ORG)
    assert len(rows) == 2
    assert rows[0]["created_at_ms"] == 2000
    assert rows[0]["direction"] == "debit"
    assert rows[1]["created_at_ms"] == 1000
    assert rows[1]["direction"] == "credit"
    assert accounts.ledger(conn, ORG, limit=1)[0]["created_at_ms"] == 2000
    assert accounts.ledger(conn, ORG, limit=1, offset=1)[0]["created_at_ms"] == 1000
    assert accounts.ledger(conn, "ghost-org") == []
    assert accounts.ledger_count(conn, "ghost-org") == 0


def test_reconcile_ok():
    conn = new_conn()
    accounts.topup(conn, org_id=ORG, amount_minor=5000, idempotency_key="k1",
                   actor_type="admin", actor_id="u1", at_ms=AT)
    result = accounts.reconcile(conn)
    assert result["ok"] is True
    assert result["issues"] == []
    assert result["groups_checked"] == 1
    by_id = {item["account_id"]: item for item in result["accounts"]}
    assert len(by_id) == 5
    assert by_id["org:o1:CNY"]["balance_minor"] == 5000
    assert by_id["org:o1:CNY"]["computed_minor"] == 5000
    assert by_id["org:o1:CNY"]["ok"] is True
    assert by_id["platform:cash"]["computed_minor"] == 5000
    assert by_id["platform:refund_clearing"]["computed_minor"] == 0


def test_reconcile_flags_tampered_balance():
    conn = new_conn()
    accounts.topup(conn, org_id=ORG, amount_minor=5000, idempotency_key="k1",
                   actor_type="admin", actor_id="u1", at_ms=AT)
    conn.execute("UPDATE mt_accounts SET balance_minor=999 WHERE id='org:o1:CNY'")
    result = accounts.reconcile(conn)
    assert result["ok"] is False
    assert len(result["issues"]) == 1
    issue = result["issues"][0]
    assert issue["type"] == "account_balance"
    assert issue["account_id"] == "org:o1:CNY"
    assert issue["stored"] == 999
    assert issue["computed"] == 5000


def test_reconcile_flags_unbalanced_group():
    conn = new_conn()
    accounts.topup(conn, org_id=ORG, amount_minor=5000, idempotency_key="k1",
                   actor_type="admin", actor_id="u1", at_ms=AT)
    # A hand-inserted one-sided entry for an unknown account: no account
    # balance is affected, only the group balance check trips.
    conn.execute(
        """INSERT INTO mt_ledger_entries
        (id,entry_group,account_id,org_id,direction,amount_minor,currency,reason,
         source_type,source_id,idempotency_key,balance_after_minor,actor_type,actor_id,memo,created_at_ms)
        VALUES('e-ghost','g-x','ghost',NULL,'debit',100,'CNY','manual','manual','s1','k-ghost',100,'admin','u1','',?)""",
        (AT,),
    )
    result = accounts.reconcile(conn)
    assert result["ok"] is False
    assert result["groups_checked"] == 2
    assert [issue["type"] for issue in result["issues"]] == ["unbalanced_group"]
    issue = result["issues"][0]
    assert issue["entry_group"] == "g-x"
    assert issue["debit"] == 100
    assert issue["credit"] == 0
