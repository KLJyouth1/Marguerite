# Tests for app.billing.state (bridge 65fcadec). Stdlib asserts only; no pytest import.
"""订单状态机 state.py 的测试：白名单跃迁、回执写入、非法/并发冲突。"""
from __future__ import annotations

import sqlite3

from app.billing import state
from app.errors import ApiError

AT = 1796176800000  # 2026-12-02 10:00 CST


def _conn():
    conn = sqlite3.connect(":memory:")
    conn.row_factory = sqlite3.Row
    conn.executescript(
        """
        CREATE TABLE mt_orders(
            id TEXT PRIMARY KEY, status TEXT,
            updated_at_ms INTEGER, cancelled_at_ms INTEGER);
        CREATE TABLE mt_order_transitions(
            id TEXT PRIMARY KEY, order_id TEXT, from_status TEXT, to_status TEXT,
            actor_type TEXT, actor_id TEXT, reason TEXT, created_at_ms INTEGER);
        """
    )
    return conn


def _insert_order(conn, order_id="ord-1", status="created", updated_at_ms=AT - 1000,
                  cancelled_at_ms=None):
    conn.execute("INSERT INTO mt_orders VALUES(?,?,?,?)",
                 (order_id, status, updated_at_ms, cancelled_at_ms))
    return dict(conn.execute("SELECT * FROM mt_orders WHERE id=?", (order_id,)).fetchone())


def _transitions(conn):
    return [dict(r) for r in conn.execute(
        "SELECT * FROM mt_order_transitions ORDER BY created_at_ms").fetchall()]


def _expect_error(fn, status_code, code):
    try:
        fn()
    except ApiError as err:
        assert err.status_code == status_code, (err.status_code, err.code)
        assert err.code == code, (err.status_code, err.code)
        return err
    raise AssertionError(f"expected ApiError {status_code} {code}")


def test_labels_and_allowed_cover_documented_states():
    assert state.LABELS["paid"] == "已支付"
    assert state.LABELS["anomaly"] == "异常待处理"
    assert state.ALLOWED["created"] == {"pending", "cancelled"}
    assert state.ALLOWED["pending"] == {"paid", "cancelled", "failed", "anomaly"}
    assert state.ALLOWED["paid"] == {"refunded", "anomaly"}
    assert state.ALLOWED["anomaly"] == {"refunded", "cancelled"}
    assert state.ALLOWED["failed"] == set()
    assert state.ALLOWED["refunded"] == set()
    assert state.ALLOWED["cancelled"] == set()


def test_created_to_pending_writes_transition_receipt():
    conn = _conn()
    order = _insert_order(conn)
    got = state.transition(conn, order, "pending", actor_type="system",
                           actor_id="pay", reason="paid link", at_ms=AT)
    assert got["status"] == "pending"
    assert got["updated_at_ms"] == AT
    assert got["cancelled_at_ms"] is None
    rows = _transitions(conn)
    assert len(rows) == 1
    assert rows[0]["order_id"] == "ord-1"
    assert (rows[0]["from_status"], rows[0]["to_status"]) == ("created", "pending")
    assert rows[0]["actor_type"] == "system" and rows[0]["actor_id"] == "pay"
    assert rows[0]["reason"] == "paid link" and rows[0]["created_at_ms"] == AT


def test_created_to_cancelled_sets_cancelled_at():
    conn = _conn()
    order = _insert_order(conn)
    got = state.transition(conn, order, "cancelled", actor_type="admin",
                           actor_id="a1", at_ms=AT)
    assert got["status"] == "cancelled"
    assert got["cancelled_at_ms"] == AT


def test_pending_to_paid():
    conn = _conn()
    order = _insert_order(conn, status="pending")
    got = state.transition(conn, order, "paid", actor_type="system", actor_id="pay", at_ms=AT)
    assert got["status"] == "paid"
    assert got["cancelled_at_ms"] is None
    assert len(_transitions(conn)) == 1


def test_pending_to_failed_and_to_anomaly():
    conn = _conn()
    order = _insert_order(conn, status="pending")
    got = state.transition(conn, order, "failed", actor_type="system", actor_id="pay", at_ms=AT)
    assert got["status"] == "failed"
    conn2 = _conn()
    order2 = _insert_order(conn2, status="pending")
    got2 = state.transition(conn2, order2, "anomaly", actor_type="system", actor_id="ops", at_ms=AT)
    assert got2["status"] == "anomaly"


def test_paid_to_refunded_and_to_anomaly():
    conn = _conn()
    order = _insert_order(conn, status="paid")
    got = state.transition(conn, order, "refunded", actor_type="admin", actor_id="a1", at_ms=AT)
    assert got["status"] == "refunded"
    assert got["cancelled_at_ms"] is None
    conn2 = _conn()
    order2 = _insert_order(conn2, status="paid")
    got2 = state.transition(conn2, order2, "anomaly", actor_type="system", actor_id="ops", at_ms=AT)
    assert got2["status"] == "anomaly"


def test_anomaly_to_refunded_and_to_cancelled():
    conn = _conn()
    order = _insert_order(conn, status="anomaly")
    got = state.transition(conn, order, "refunded", actor_type="admin", actor_id="a1", at_ms=AT)
    assert got["status"] == "refunded"
    conn2 = _conn()
    order2 = _insert_order(conn2, status="anomaly")
    got2 = state.transition(conn2, order2, "cancelled", actor_type="admin", actor_id="a1", at_ms=AT)
    assert got2["status"] == "cancelled"
    assert got2["cancelled_at_ms"] == AT


def test_same_status_returns_order_unchanged_without_receipt():
    conn = _conn()
    order = _insert_order(conn, status="pending")
    got = state.transition(conn, order, "pending", actor_type="system", actor_id="x", at_ms=AT)
    assert got == order
    assert got["updated_at_ms"] == AT - 1000  # untouched
    assert _transitions(conn) == []


def test_unknown_target_status_422():
    conn = _conn()
    order = _insert_order(conn)
    err = _expect_error(
        lambda: state.transition(conn, order, "shipped", actor_type="a", actor_id="a", at_ms=AT),
        422, "ORDER_STATUS_INVALID")
    assert "shipped" in err.message
    assert _transitions(conn) == []


def test_illegal_created_to_paid_409():
    conn = _conn()
    order = _insert_order(conn)
    err = _expect_error(
        lambda: state.transition(conn, order, "paid", actor_type="a", actor_id="a", at_ms=AT),
        409, "ORDER_STATE_CONFLICT")
    assert "已创建" in err.message and "已支付" in err.message
    row = conn.execute("SELECT status FROM mt_orders WHERE id='ord-1'").fetchone()
    assert row["status"] == "created"
    assert _transitions(conn) == []


def test_illegal_paid_to_pending_409():
    conn = _conn()
    order = _insert_order(conn, status="paid")
    _expect_error(
        lambda: state.transition(conn, order, "pending", actor_type="a", actor_id="a", at_ms=AT),
        409, "ORDER_STATE_CONFLICT")


def test_terminal_states_have_no_outgoing_transitions():
    for status in ("failed", "refunded", "cancelled"):
        conn = _conn()
        order = _insert_order(conn, status=status)
        _expect_error(
            lambda: state.transition(conn, order, "pending", actor_type="a", actor_id="a", at_ms=AT),
            409, "ORDER_STATE_CONFLICT")
        assert _transitions(conn) == []


def test_anomaly_cannot_go_back_to_paid():
    conn = _conn()
    order = _insert_order(conn, status="anomaly")
    _expect_error(
        lambda: state.transition(conn, order, "paid", actor_type="a", actor_id="a", at_ms=AT),
        409, "ORDER_STATE_CONFLICT")


def test_stale_order_snapshot_reports_concurrency_conflict():
    # 调用方手里的 order 还是 created，但库里已是 pending：带 status 条件的
    # UPDATE 命中 0 行，必须报并发冲突而不是静默成功。
    conn = _conn()
    stale = _insert_order(conn, status="created")
    conn.execute("UPDATE mt_orders SET status='pending' WHERE id='ord-1'")
    err = _expect_error(
        lambda: state.transition(conn, stale, "pending", actor_type="a", actor_id="a", at_ms=AT),
        409, "ORDER_STATE_CONFLICT")
    assert "并发更新" in err.message
    assert _transitions(conn) == []
    row = conn.execute("SELECT status FROM mt_orders WHERE id='ord-1'").fetchone()
    assert row["status"] == "pending"


def test_transition_returns_fresh_row_from_db():
    conn = _conn()
    order = _insert_order(conn)
    got = state.transition(conn, order, "pending", actor_type="system", actor_id="pay", at_ms=AT)
    fresh = dict(conn.execute("SELECT * FROM mt_orders WHERE id='ord-1'").fetchone())
    assert got == fresh
