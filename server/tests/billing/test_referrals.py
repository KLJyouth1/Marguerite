# Tests for app.billing.referrals (bridge 65fcadec). Stdlib asserts only; no pytest import.
from __future__ import annotations

import sqlite3

from app.billing import referrals
from app.errors import ApiError

AT = 1_700_000_000_000


def _connection():
    connection = sqlite3.connect(":memory:")
    connection.row_factory = sqlite3.Row
    connection.executescript(
        """
        CREATE TABLE mt_orgs(id TEXT PRIMARY KEY);
        CREATE TABLE mt_referral_codes(
            code TEXT PRIMARY KEY, org_id TEXT, created_at_ms INTEGER);
        CREATE TABLE mt_referrals(
            id TEXT PRIMARY KEY, code TEXT, referrer_org_id TEXT,
            invitee_org_id TEXT, status TEXT, reward_minor INTEGER,
            rewarded_at_ms INTEGER, created_at_ms INTEGER);
        CREATE TABLE mt_audit_log(
            id TEXT, org_id TEXT, actor_type TEXT, actor_id TEXT, action TEXT,
            object_type TEXT, object_id TEXT, request_id TEXT,
            before_json TEXT, after_json TEXT, result TEXT, created_at_ms INTEGER);
        CREATE TABLE mt_orders(
            id TEXT PRIMARY KEY, org_id TEXT, status TEXT, trial_id TEXT);
        CREATE TABLE mt_accounts(
            id TEXT PRIMARY KEY, owner_type TEXT, org_id TEXT, code TEXT,
            name TEXT, currency TEXT, normal_side TEXT, balance_minor INTEGER,
            created_at_ms INTEGER, updated_at_ms INTEGER);
        CREATE TABLE mt_ledger_entries(
            id TEXT PRIMARY KEY, entry_group TEXT, account_id TEXT, org_id TEXT,
            direction TEXT, amount_minor INTEGER, currency TEXT, reason TEXT,
            source_type TEXT, source_id TEXT, idempotency_key TEXT,
            balance_after_minor INTEGER, actor_type TEXT, actor_id TEXT,
            memo TEXT, created_at_ms INTEGER);
        """
    )
    for org_id in ("org-referrer", "org-invitee", "org-other"):
        connection.execute("INSERT INTO mt_orgs(id) VALUES(?)", (org_id,))
    return connection


def _add_order(connection, order_id, org_id, status="paid", trial_id=None):
    connection.execute(
        "INSERT INTO mt_orders(id,org_id,status,trial_id) VALUES(?,?,?,?)",
        (order_id, org_id, status, trial_id),
    )


def _add_referral(connection, referral_id="ref-1", code="MGABCD1234",
                  referrer="org-referrer", invitee="org-invitee",
                  status="pending", reward_minor=None, created_at_ms=AT):
    if reward_minor is None:
        reward_minor = referrals.DEFAULT_REWARD_MINOR
    connection.execute(
        """INSERT INTO mt_referrals
        (id,code,referrer_org_id,invitee_org_id,status,reward_minor,
         rewarded_at_ms,created_at_ms) VALUES(?,?,?,?,?,?,NULL,?)""",
        (referral_id, code, referrer, invitee, status, reward_minor, created_at_ms),
    )


def _account_balance(connection, org_id):
    row = connection.execute(
        "SELECT balance_minor FROM mt_accounts WHERE id=?",
        (f"org:{org_id}:CNY",),
    ).fetchone()
    return int(row["balance_minor"]) if row is not None else 0


def _count(connection, table, where="", params=()):
    row = connection.execute(
        f"SELECT COUNT(*) AS n FROM {table} {where}", params
    ).fetchone()
    return int(row["n"])


def test_code_for_org_creates_and_reuses_code():
    connection = _connection()
    code = referrals.code_for_org(connection, "org-referrer")
    assert code.startswith("MG")
    assert len(code) == 10
    assert code == code.upper()
    assert referrals.code_for_org(connection, "org-referrer") == code
    assert _count(connection, "mt_referral_codes") == 1


def test_code_for_org_missing_org_raises_404():
    connection = _connection()
    try:
        referrals.code_for_org(connection, "org-missing")
    except ApiError as err:
        assert err.status_code == 404
        assert err.code == "ORG_NOT_FOUND"
    else:
        assert False, "expected ApiError for missing org"


def test_attach_empty_code_returns_none():
    connection = _connection()
    assert referrals.attach(connection, org_id="org-invitee", code="", at_ms=AT) is None
    assert referrals.attach(connection, org_id="org-invitee", code="   ", at_ms=AT) is None
    assert _count(connection, "mt_referrals") == 0


def test_attach_invalid_code_raises_422():
    connection = _connection()
    try:
        referrals.attach(connection, org_id="org-invitee", code="MGNOPE1234", at_ms=AT)
    except ApiError as err:
        assert err.status_code == 422
        assert err.code == "REFERRAL_CODE_INVALID"
    else:
        assert False, "expected ApiError for unknown code"


def test_attach_self_code_raises_422():
    connection = _connection()
    code = referrals.code_for_org(connection, "org-referrer")
    try:
        referrals.attach(connection, org_id="org-referrer", code=code, at_ms=AT)
    except ApiError as err:
        assert err.status_code == 422
        assert err.code == "REFERRAL_SELF_INVALID"
    else:
        assert False, "expected ApiError for self referral"


def test_attach_success_creates_pending_and_audit():
    connection = _connection()
    code = referrals.code_for_org(connection, "org-referrer")
    result = referrals.attach(connection, org_id="org-invitee", code=code, at_ms=AT)
    assert result is not None
    assert result["code"] == code
    assert result["referrer_org_id"] == "org-referrer"
    assert result["invitee_org_id"] == "org-invitee"
    assert result["status"] == "pending"
    assert result["reward_minor"] == referrals.DEFAULT_REWARD_MINOR
    assert result["rewarded_at_ms"] is None
    assert result["created_at_ms"] == AT
    audit = connection.execute(
        "SELECT action, object_type, object_id FROM mt_audit_log"
    ).fetchone()
    assert audit["action"] == "referral.attach"
    assert audit["object_type"] == "referral"
    assert audit["object_id"] == result["id"]


def test_attach_same_code_returns_existing_without_duplicate():
    connection = _connection()
    code = referrals.code_for_org(connection, "org-referrer")
    first = referrals.attach(connection, org_id="org-invitee", code=code, at_ms=AT)
    second = referrals.attach(connection, org_id="org-invitee", code=code, at_ms=AT + 1000)
    assert second["id"] == first["id"]
    assert second["status"] == "pending"
    assert _count(connection, "mt_referrals") == 1


def test_attach_different_code_when_attached_raises_409():
    connection = _connection()
    code_a = referrals.code_for_org(connection, "org-referrer")
    code_b = referrals.code_for_org(connection, "org-other")
    referrals.attach(connection, org_id="org-invitee", code=code_a, at_ms=AT)
    try:
        referrals.attach(connection, org_id="org-invitee", code=code_b, at_ms=AT)
    except ApiError as err:
        assert err.status_code == 409
        assert err.code == "REFERRAL_ALREADY_ATTACHED"
    else:
        assert False, "expected ApiError for second code"


def test_attach_normalizes_code():
    connection = _connection()
    code = referrals.code_for_org(connection, "org-referrer")
    result = referrals.attach(
        connection, org_id="org-invitee", code=f"  {code.lower()}  ", at_ms=AT
    )
    assert result is not None
    assert result["code"] == code


def test_reward_on_first_paid_no_referral_returns_none():
    connection = _connection()
    _add_order(connection, "order-1", "org-invitee")
    assert referrals.reward_on_first_paid(connection, org_id="org-invitee", at_ms=AT) is None


def test_reward_on_first_paid_no_paid_order_stays_pending():
    connection = _connection()
    _add_referral(connection)
    assert referrals.reward_on_first_paid(connection, org_id="org-invitee", at_ms=AT) is None
    row = connection.execute(
        "SELECT status FROM mt_referrals WHERE id='ref-1'"
    ).fetchone()
    assert row["status"] == "pending"


def test_reward_on_first_paid_trial_order_does_not_count():
    connection = _connection()
    _add_referral(connection)
    _add_order(connection, "order-trial", "org-invitee", status="paid", trial_id="trial-1")
    assert referrals.reward_on_first_paid(connection, org_id="org-invitee", at_ms=AT) is None
    row = connection.execute(
        "SELECT status FROM mt_referrals WHERE id='ref-1'"
    ).fetchone()
    assert row["status"] == "pending"
    _add_order(connection, "order-real", "org-invitee", status="paid", trial_id=None)
    result = referrals.reward_on_first_paid(connection, org_id="org-invitee", at_ms=AT)
    assert result is not None
    assert result["status"] == "rewarded"


def test_reward_on_first_paid_exactly_one_paid_rewards_referrer():
    connection = _connection()
    _add_referral(connection)
    _add_order(connection, "order-1", "org-invitee")
    result = referrals.reward_on_first_paid(
        connection, org_id="org-invitee", actor_id="system", at_ms=AT
    )
    assert result is not None
    assert result["status"] == "rewarded"
    assert result["rewarded_at_ms"] == AT
    assert _account_balance(connection, "org-referrer") == referrals.DEFAULT_REWARD_MINOR
    assert _count(connection, "mt_ledger_entries") == 2
    audit = connection.execute(
        "SELECT action, org_id FROM mt_audit_log WHERE action='referral.reward'"
    ).fetchone()
    assert audit is not None
    assert audit["org_id"] == "org-referrer"


def test_reward_on_first_paid_refunded_order_counts_as_paid():
    connection = _connection()
    _add_referral(connection)
    _add_order(connection, "order-1", "org-invitee", status="refunded")
    result = referrals.reward_on_first_paid(connection, org_id="org-invitee", at_ms=AT)
    assert result is not None
    assert result["status"] == "rewarded"
    assert _account_balance(connection, "org-referrer") == referrals.DEFAULT_REWARD_MINOR


def test_reward_on_first_paid_second_paid_voids_referral():
    connection = _connection()
    _add_referral(connection)
    _add_order(connection, "order-1", "org-invitee")
    _add_order(connection, "order-2", "org-invitee")
    assert referrals.reward_on_first_paid(connection, org_id="org-invitee", at_ms=AT) is None
    row = connection.execute(
        "SELECT status FROM mt_referrals WHERE id='ref-1'"
    ).fetchone()
    assert row["status"] == "void"
    assert _account_balance(connection, "org-referrer") == 0
    assert _count(connection, "mt_ledger_entries") == 0


def test_reward_on_first_paid_zero_reward_marks_rewarded_without_payment():
    connection = _connection()
    _add_referral(connection, reward_minor=0)
    _add_order(connection, "order-1", "org-invitee")
    result = referrals.reward_on_first_paid(connection, org_id="org-invitee", at_ms=AT)
    assert result is not None
    assert result["status"] == "rewarded"
    assert _count(connection, "mt_ledger_entries") == 0
    assert _count(connection, "mt_accounts") == 0


def test_reward_on_first_paid_already_rewarded_returns_none():
    connection = _connection()
    _add_referral(connection)
    _add_order(connection, "order-1", "org-invitee")
    first = referrals.reward_on_first_paid(connection, org_id="org-invitee", at_ms=AT)
    assert first is not None
    assert first["status"] == "rewarded"
    assert referrals.reward_on_first_paid(connection, org_id="org-invitee", at_ms=AT) is None
    assert _count(connection, "mt_ledger_entries") == 2


def test_list_referrals_all_filtered_and_limit():
    connection = _connection()
    _add_referral(connection, "ref-1", referrer="org-referrer", invitee="org-invitee", created_at_ms=AT)
    _add_referral(connection, "ref-2", referrer="org-other", invitee="org-invitee", created_at_ms=AT + 1000)
    _add_referral(connection, "ref-3", referrer="org-referrer", invitee="org-other", created_at_ms=AT + 2000)
    all_rows = referrals.list_referrals(connection)
    assert [row["id"] for row in all_rows] == ["ref-3", "ref-2", "ref-1"]
    as_referrer = referrals.list_referrals(connection, "org-referrer")
    assert [row["id"] for row in as_referrer] == ["ref-3", "ref-1"]
    as_invitee = referrals.list_referrals(connection, "org-other")
    assert [row["id"] for row in as_invitee] == ["ref-3", "ref-2"]
    limited = referrals.list_referrals(connection, limit=1)
    assert [row["id"] for row in limited] == ["ref-3"]
    assert referrals.list_referrals(connection, "org-missing") == []
