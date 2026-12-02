# Tests for app.billing.coupons (bridge 65fcadec). Stdlib asserts only; no pytest import.
from __future__ import annotations

import json
import sqlite3

from app.billing import coupons
from app.errors import ApiError

AT = 1_000
ORG = "o1"


def new_conn():
    conn = sqlite3.connect(":memory:")
    conn.row_factory = sqlite3.Row
    conn.execute(
        """CREATE TABLE mt_coupons (
            code TEXT PRIMARY KEY, name TEXT, kind TEXT, value INTEGER,
            max_discount_minor INTEGER, min_amount_minor INTEGER, active INTEGER,
            valid_from_ms INTEGER, valid_to_ms INTEGER, total_limit INTEGER,
            used_count INTEGER, per_user_limit INTEGER, stackable INTEGER,
            stack_group TEXT, updated_at_ms INTEGER)"""
    )
    conn.execute(
        """CREATE TABLE mt_coupon_redemptions (
            id TEXT PRIMARY KEY, coupon_code TEXT, org_id TEXT, user_id TEXT,
            order_id TEXT, discount_minor INTEGER, status TEXT,
            created_at_ms INTEGER, updated_at_ms INTEGER)"""
    )
    return conn


COUPON_COLUMNS = (
    "code", "name", "kind", "value", "max_discount_minor", "min_amount_minor",
    "active", "valid_from_ms", "valid_to_ms", "total_limit", "used_count",
    "per_user_limit", "stackable", "stack_group", "updated_at_ms",
)


def seed_coupon(conn, code, **overrides):
    row = {
        "code": code, "name": code, "kind": "fixed", "value": 500,
        "max_discount_minor": None, "min_amount_minor": 0, "active": 1,
        "valid_from_ms": 0, "valid_to_ms": 10_000, "total_limit": None,
        "used_count": 0, "per_user_limit": 10, "stackable": 1,
        "stack_group": "g-" + code, "updated_at_ms": 0,
    }
    row.update(overrides)
    conn.execute(
        "INSERT INTO mt_coupons(" + ",".join(COUPON_COLUMNS) + ") VALUES("
        + ",".join("?" * len(COUPON_COLUMNS)) + ")",
        tuple(row[column] for column in COUPON_COLUMNS),
    )


def seed_redemption(conn, code, org_id=ORG, order_id="ord-1", status="reserved",
                    discount_minor=500, user_id="u1"):
    conn.execute(
        """INSERT INTO mt_coupon_redemptions
        (id,coupon_code,org_id,user_id,order_id,discount_minor,status,created_at_ms,updated_at_ms)
        VALUES(?,?,?,?,?,?,?, ?,?)""",
        ("r-" + code + "-" + order_id, code, org_id, user_id, order_id,
         discount_minor, status, AT, AT),
    )


def used_count(conn, code):
    return conn.execute(
        "SELECT used_count FROM mt_coupons WHERE code=?", (code,)
    ).fetchone()["used_count"]


def expect_error(fn, status_code, code):
    try:
        fn()
    except ApiError as exc:
        assert exc.status_code == status_code, (exc.status_code, exc.code)
        assert exc.code == code, exc.code
    else:
        assert False, f"expected ApiError {status_code} {code}"


def test_normalize():
    assert coupons.normalize(" save20 ") == "SAVE20"
    assert coupons.normalize("Save20") == "SAVE20"
    assert coupons.normalize("") == ""
    assert coupons.normalize(None) == ""
    assert coupons.MAX_CODES_PER_ORDER == 3


def test_quote_empty_and_dedupes():
    conn = new_conn()
    assert coupons.quote(conn, [], ORG, 10000, at_ms=AT) == {
        "codes": [], "items": [], "discount_minor": 0, "stack_group": None,
    }
    assert coupons.quote(conn, ["  ", ""], ORG, 10000, at_ms=AT)["codes"] == []
    seed_coupon(conn, "SAVE")
    result = coupons.quote(conn, ["save", " SAVE "], ORG, 10000, at_ms=AT)
    assert result["codes"] == ["SAVE"]
    assert len(result["items"]) == 1


def test_quote_percent_discount():
    conn = new_conn()
    seed_coupon(conn, "P20", kind="percent", value=2000)
    result = coupons.quote(conn, ["P20"], ORG, 10000, at_ms=AT)
    assert result["discount_minor"] == 2000
    assert result["items"][0]["discount_minor"] == 2000
    assert result["items"][0]["kind"] == "percent"
    assert result["items"][0]["value"] == 2000
    assert result["stack_group"] == "g-P20"
    assert json.loads(result["snapshot"]) == result["items"]


def test_quote_percent_capped_by_max_discount():
    conn = new_conn()
    seed_coupon(conn, "P50", kind="percent", value=5000, max_discount_minor=1500)
    result = coupons.quote(conn, ["P50"], ORG, 10000, at_ms=AT)
    assert result["discount_minor"] == 1500


def test_quote_fixed_discount_capped_by_remaining():
    conn = new_conn()
    seed_coupon(conn, "FIX", kind="fixed", value=500)
    assert coupons.quote(conn, ["FIX"], ORG, 10000, at_ms=AT)["discount_minor"] == 500
    # Discount never exceeds the remaining order amount.
    assert coupons.quote(conn, ["FIX"], ORG, 300, at_ms=AT)["discount_minor"] == 300


def test_quote_too_many_codes():
    conn = new_conn()
    for code in ("A", "B", "C", "D"):
        seed_coupon(conn, code)
    expect_error(
        lambda: coupons.quote(conn, ["A", "B", "C", "D"], ORG, 10000, at_ms=AT),
        422, "COUPON_TOO_MANY",
    )


def test_quote_unknown_code():
    conn = new_conn()
    expect_error(
        lambda: coupons.quote(conn, ["NOPE"], ORG, 10000, at_ms=AT),
        404, "COUPON_NOT_FOUND",
    )


def test_quote_inactive():
    conn = new_conn()
    seed_coupon(conn, "OFF", active=0)
    expect_error(
        lambda: coupons.quote(conn, ["OFF"], ORG, 10000, at_ms=AT),
        409, "COUPON_INACTIVE",
    )


def test_quote_expired_and_not_yet_valid():
    conn = new_conn()
    seed_coupon(conn, "OLD", valid_from_ms=0, valid_to_ms=AT)
    expect_error(
        lambda: coupons.quote(conn, ["OLD"], ORG, 10000, at_ms=AT),
        409, "COUPON_EXPIRED",
    )
    seed_coupon(conn, "SOON", valid_from_ms=AT + 1, valid_to_ms=10_000)
    expect_error(
        lambda: coupons.quote(conn, ["SOON"], ORG, 10000, at_ms=AT),
        409, "COUPON_EXPIRED",
    )


def test_quote_min_amount():
    conn = new_conn()
    seed_coupon(conn, "BIG", min_amount_minor=5000)
    expect_error(
        lambda: coupons.quote(conn, ["BIG"], ORG, 4999, at_ms=AT),
        422, "COUPON_MIN_AMOUNT",
    )
    assert coupons.quote(conn, ["BIG"], ORG, 5000, at_ms=AT)["discount_minor"] == 500


def test_quote_exhausted():
    conn = new_conn()
    seed_coupon(conn, "ONE", total_limit=1, used_count=1)
    expect_error(
        lambda: coupons.quote(conn, ["ONE"], ORG, 10000, at_ms=AT),
        409, "COUPON_EXHAUSTED",
    )


def test_quote_user_limit():
    conn = new_conn()
    seed_coupon(conn, "UL", per_user_limit=1)
    seed_redemption(conn, "UL")
    expect_error(
        lambda: coupons.quote(conn, ["UL"], ORG, 10000, at_ms=AT),
        409, "COUPON_USER_LIMIT",
    )
    # A void redemption does not count against the per-user limit.
    conn2 = new_conn()
    seed_coupon(conn2, "UL", per_user_limit=1)
    seed_redemption(conn2, "UL", status="void")
    assert coupons.quote(conn2, ["UL"], ORG, 10000, at_ms=AT)["discount_minor"] == 500


def test_quote_not_stackable():
    conn = new_conn()
    seed_coupon(conn, "A", stackable=1)
    seed_coupon(conn, "B", stackable=0)
    expect_error(
        lambda: coupons.quote(conn, ["A", "B"], ORG, 10000, at_ms=AT),
        409, "COUPON_NOT_STACKABLE",
    )


def test_quote_group_conflict():
    conn = new_conn()
    seed_coupon(conn, "A", stackable=1, stack_group="promo")
    seed_coupon(conn, "B", stackable=1, stack_group="promo")
    expect_error(
        lambda: coupons.quote(conn, ["A", "B"], ORG, 10000, at_ms=AT),
        409, "COUPON_GROUP_CONFLICT",
    )


def test_quote_stacking_sequential_on_remaining():
    conn = new_conn()
    seed_coupon(conn, "P10", kind="percent", value=1000, stack_group="g-a")
    seed_coupon(conn, "FIX", kind="fixed", value=500, stack_group="g-b")
    result = coupons.quote(conn, ["FIX", "P10"], ORG, 10000, at_ms=AT)
    # Sorted by (stack_group, code): P10 first on 10000 -> 1000, then FIX on 9000 -> 500.
    assert result["codes"] == ["P10", "FIX"]
    assert [item["discount_minor"] for item in result["items"]] == [1000, 500]
    assert result["discount_minor"] == 1500
    assert result["stack_group"] is None


def test_quote_single_stack_group_returned():
    conn = new_conn()
    seed_coupon(conn, "ONLY", stack_group="welcome")
    result = coupons.quote(conn, ["ONLY"], ORG, 10000, at_ms=AT)
    assert result["stack_group"] == "welcome"
    assert result["items"][0]["stackable"] is True
    assert result["items"][0]["stack_group"] == "welcome"
    assert result["items"][0]["name"] == "ONLY"


def test_reserve_commit_release_cycle():
    conn = new_conn()
    seed_coupon(conn, "SAVE")
    quoted = coupons.quote(conn, ["SAVE"], ORG, 10000, at_ms=AT)
    coupons.reserve(conn, quoted, org_id=ORG, user_id="u1", order_id="ord-1", at_ms=AT)
    assert used_count(conn, "SAVE") == 1
    rows = conn.execute("SELECT * FROM mt_coupon_redemptions").fetchall()
    assert len(rows) == 1
    assert rows[0]["status"] == "reserved"
    assert rows[0]["discount_minor"] == 500
    assert rows[0]["order_id"] == "ord-1"
    coupons.commit(conn, "ord-1", at_ms=AT + 1)
    assert conn.execute(
        "SELECT status FROM mt_coupon_redemptions WHERE order_id='ord-1'"
    ).fetchone()["status"] == "used"
    assert coupons.reconcile(conn) == []

    quoted2 = coupons.quote(conn, ["SAVE"], ORG, 10000, at_ms=AT)
    coupons.reserve(conn, quoted2, org_id=ORG, user_id="u1", order_id="ord-2", at_ms=AT)
    assert used_count(conn, "SAVE") == 2
    released = coupons.release(conn, "ord-2", at_ms=AT + 2)
    assert released == ["SAVE"]
    assert used_count(conn, "SAVE") == 1
    assert conn.execute(
        "SELECT status FROM mt_coupon_redemptions WHERE order_id='ord-2'"
    ).fetchone()["status"] == "void"
    assert coupons.reconcile(conn) == []
    assert coupons.release(conn, "ord-nothing", at_ms=AT) == []


def test_reserve_exhausted():
    conn = new_conn()
    seed_coupon(conn, "ONE", total_limit=1, used_count=1)
    quoted = {"items": [{"code": "ONE", "discount_minor": 500}]}
    expect_error(
        lambda: coupons.reserve(conn, quoted, org_id=ORG, user_id="u1",
                                order_id="ord-1", at_ms=AT),
        409, "COUPON_EXHAUSTED",
    )
    assert conn.execute("SELECT COUNT(*) AS n FROM mt_coupon_redemptions").fetchone()["n"] == 0
    # An inactive coupon also fails the reserve UPDATE the same way.
    seed_coupon(conn, "OFF", active=0)
    quoted_off = {"items": [{"code": "OFF", "discount_minor": 500}]}
    expect_error(
        lambda: coupons.reserve(conn, quoted_off, org_id=ORG, user_id="u1",
                                order_id="ord-2", at_ms=AT),
        409, "COUPON_EXHAUSTED",
    )


def test_reserve_user_limit_rolls_back_used_count():
    conn = new_conn()
    seed_coupon(conn, "UL", per_user_limit=1)
    seed_redemption(conn, "UL")
    quoted = {"items": [{"code": "UL", "discount_minor": 500}]}
    expect_error(
        lambda: coupons.reserve(conn, quoted, org_id=ORG, user_id="u1",
                                order_id="ord-2", at_ms=AT),
        409, "COUPON_USER_LIMIT",
    )
    assert used_count(conn, "UL") == 0
    assert conn.execute("SELECT COUNT(*) AS n FROM mt_coupon_redemptions").fetchone()["n"] == 1


def test_reconcile_matches_and_flags_mismatch():
    conn = new_conn()
    seed_coupon(conn, "A")
    seed_coupon(conn, "B")
    assert coupons.reconcile(conn) == []
    seed_redemption(conn, "B", status="used")
    conn.execute("UPDATE mt_coupons SET used_count=3 WHERE code='B'")
    result = coupons.reconcile(conn)
    assert result == [{"code": "B", "used_count": 3, "counted": 1}]
