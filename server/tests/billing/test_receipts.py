# Tests for app.billing.receipts (bridge 65fcadec). Stdlib asserts only; no pytest import.
from __future__ import annotations

import json
import sqlite3

from app.billing import receipts

AT = 1_700_000_000_000


def new_conn():
    conn = sqlite3.connect(":memory:")
    conn.row_factory = sqlite3.Row
    conn.execute(
        """CREATE TABLE mt_fulfillment_receipts (
            id TEXT PRIMARY KEY, order_id TEXT, entitlement_id TEXT, action TEXT,
            plan_code TEXT, plan_version INTEGER, token_quota INTEGER, edg_quota INTEGER,
            feature_keys_json TEXT, status TEXT, detail_json TEXT, created_at_ms INTEGER)"""
    )
    conn.execute(
        """CREATE TABLE mt_refunds (
            id TEXT PRIMARY KEY, order_id TEXT, channel TEXT, amount_minor INTEGER,
            status TEXT, provider_ref TEXT, reason TEXT, actor_type TEXT,
            actor_id TEXT, created_at_ms INTEGER)"""
    )
    return conn


ORDER = {"id": "ord-1", "plan_code": "pro", "plan_version": 3}
PLAN = {"token_quota": 1_000_000, "edg_quota": 5}


def test_record_with_plan():
    conn = new_conn()
    result = receipts.record(
        conn, order=ORDER, entitlement_id="ent-1", action="grant", plan=PLAN,
        feature_keys=["chat", "video"], status="succeeded",
        detail={"source": "order", "note": "首单"}, at_ms=AT,
    )
    assert result["order_id"] == "ord-1"
    assert result["entitlement_id"] == "ent-1"
    assert result["action"] == "grant"
    assert result["plan_code"] == "pro"
    assert result["plan_version"] == 3
    assert result["token_quota"] == 1_000_000
    assert result["edg_quota"] == 5
    assert json.loads(result["feature_keys_json"]) == ["chat", "video"]
    assert result["status"] == "succeeded"
    assert json.loads(result["detail_json"]) == {"source": "order", "note": "首单"}
    assert result["created_at_ms"] == AT
    assert result["id"]
    stored = conn.execute(
        "SELECT * FROM mt_fulfillment_receipts WHERE id=?", (result["id"],)
    ).fetchone()
    assert stored is not None
    assert stored["order_id"] == "ord-1"


def test_record_without_plan_zero_quota():
    conn = new_conn()
    result = receipts.record(
        conn, order=ORDER, entitlement_id=None, action="revoke", plan=None,
        feature_keys=[], status="succeeded", detail={}, at_ms=AT,
    )
    assert result["token_quota"] == receipts.NO_QUOTA == 0
    assert result["edg_quota"] == 0
    assert result["entitlement_id"] is None
    assert json.loads(result["feature_keys_json"]) == []
    assert json.loads(result["detail_json"]) == {}


def test_record_refund_defaults():
    conn = new_conn()
    result = receipts.record_refund(
        conn, order=ORDER, entitlement_id="ent-1", channel="sandbox",
        amount_minor=1200, plan=PLAN, at_ms=AT,
    )
    assert result["order_id"] == "ord-1"
    assert result["channel"] == "sandbox"
    assert result["amount_minor"] == 1200
    assert result["status"] == "succeeded"
    assert result["provider_ref"] == ""
    assert result["reason"] == ""
    assert result["actor_type"] == "system"
    assert result["actor_id"] == "system"
    assert result["created_at_ms"] == AT
    assert result["id"]
    stored = conn.execute(
        "SELECT * FROM mt_refunds WHERE id=?", (result["id"],)
    ).fetchone()
    assert stored is not None
    assert stored["status"] == "succeeded"


def test_record_refund_custom_fields():
    conn = new_conn()
    result = receipts.record_refund(
        conn, order=ORDER, entitlement_id=None, channel="wechat",
        amount_minor=500, plan=None, at_ms=AT,
        actor_type="admin", actor_id="u1",
        reason="重复扣款", provider_ref="wx-ref-9",
    )
    assert result["channel"] == "wechat"
    assert result["amount_minor"] == 500
    assert result["status"] == "succeeded"
    assert result["actor_type"] == "admin"
    assert result["actor_id"] == "u1"
    assert result["reason"] == "重复扣款"
    assert result["provider_ref"] == "wx-ref-9"
