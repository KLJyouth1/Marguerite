# Tests for app.billing.admin_api (bridge 65fcadec). Stdlib asserts only; no pytest import.
"""只测 admin_api 的纯 helper（不碰 Request/Response/Database/外部服务）。

触库 helper 用标准库 sqlite3 内存库，只建其 SQL 实际触到的表和列；
不使用 app.multitenant.db.Database。路由 handler 一律不测（需 HTTP 层
与 Database，见文件末尾注释的清单）。
"""
from __future__ import annotations

import json
import sqlite3

from app.billing import admin_api
from app.errors import ApiError


# ---------------------------------------------------------------------------
# 内存库小工具
# ---------------------------------------------------------------------------

def _conn():
    conn = sqlite3.connect(":memory:")
    conn.row_factory = sqlite3.Row
    return conn


def _exec(conn, sql, params=()):
    conn.execute(sql, params)


def _expect_api_error(call, status_code, code):
    """内联异常断言：call() 必须抛 ApiError(status_code, code)，否则失败。"""
    try:
        call()
    except ApiError as exc:
        assert exc.status_code == status_code, exc.status_code
        assert exc.code == code, exc.code
        assert exc.message, "ApiError message must not be empty"
        return exc
    assert False, f"expected ApiError({status_code}, {code!r}), nothing raised"


def _orgs_table(conn):
    _exec(conn, "CREATE TABLE mt_orgs (id TEXT PRIMARY KEY, name TEXT, status TEXT,"
                " created_at_ms INTEGER, updated_at_ms INTEGER)")


def _grant_tables(conn):
    _exec(conn, """CREATE TABLE mt_reset_card_grants (
        id TEXT PRIMARY KEY, idempotency_key TEXT, actor_id TEXT, filter_json TEXT,
        count_per_org INTEGER, expires_at_ms INTEGER, reason TEXT, status TEXT,
        total_orgs INTEGER, succeeded_orgs INTEGER, failed_orgs INTEGER,
        cards_issued INTEGER, last_error TEXT, created_at_ms INTEGER,
        updated_at_ms INTEGER, completed_at_ms INTEGER)""")
    _exec(conn, """CREATE TABLE mt_reset_card_grant_items (
        grant_id TEXT, org_id TEXT, status TEXT, attempts INTEGER,
        cards_issued INTEGER, error_code TEXT, error_message TEXT,
        updated_at_ms INTEGER, UNIQUE(grant_id, org_id))""")
    _exec(conn, """CREATE TABLE mt_reset_cards (
        id TEXT PRIMARY KEY, org_id TEXT, code_hash TEXT, code_hint TEXT,
        status TEXT, source TEXT, source_id TEXT, source_index INTEGER,
        reason TEXT, created_by TEXT, created_at_ms INTEGER,
        expires_at_ms INTEGER, redeemed_at_ms INTEGER, redeemed_by TEXT)""")
    _exec(conn, """CREATE TABLE mt_audit_log (
        id TEXT PRIMARY KEY, org_id TEXT, actor_type TEXT, actor_id TEXT,
        action TEXT, object_type TEXT, object_id TEXT, request_id TEXT,
        before_json TEXT, after_json TEXT, result TEXT, created_at_ms INTEGER)""")


# ---------------------------------------------------------------------------
# _check
# ---------------------------------------------------------------------------

def test_check_true_passes_silently():
    assert admin_api._check(True, "ANY_CODE", "must not raise") is None


def test_check_false_raises_readback_mismatch_500():
    # 注意：_check 固定抛 500/READBACK_MISMATCH，传入的 code 参数实际被忽略。
    exc = _expect_api_error(
        lambda: admin_api._check(False, "CALLER_CODE", "回读不一致"),
        500, "READBACK_MISMATCH")
    assert exc.message == "回读不一致"


def test_check_false_with_falsy_condition_values():
    _expect_api_error(lambda: admin_api._check(0, "X", "zero"), 500, "READBACK_MISMATCH")
    _expect_api_error(lambda: admin_api._check("", "X", "empty"), 500, "READBACK_MISMATCH")


# ---------------------------------------------------------------------------
# _order / _order_owner
# ---------------------------------------------------------------------------

def _orders_table(conn):
    _exec(conn, "CREATE TABLE mt_orders (id TEXT PRIMARY KEY, org_id TEXT,"
                " plan_code TEXT, status TEXT, amount_minor INTEGER)")


def test_order_returns_row_when_found():
    conn = _conn()
    _orders_table(conn)
    _exec(conn, "INSERT INTO mt_orders VALUES('ord-1','o1','cloud_starter','paid',3900)")
    row = admin_api._order(conn, "ord-1")
    assert row["id"] == "ord-1"
    assert row["status"] == "paid"
    assert row["amount_minor"] == 3900


def test_order_missing_raises_404():
    conn = _conn()
    _orders_table(conn)
    _expect_api_error(lambda: admin_api._order(conn, "nope"), 404, "ORDER_NOT_FOUND")


def _memberships_table(conn):
    _exec(conn, "CREATE TABLE mt_memberships (org_id TEXT, user_id TEXT,"
                " role TEXT, created_at_ms INTEGER)")


def test_order_owner_returns_earliest_owner():
    conn = _conn()
    _memberships_table(conn)
    _exec(conn, "INSERT INTO mt_memberships VALUES('o1','u-late','owner',2000)")
    _exec(conn, "INSERT INTO mt_memberships VALUES('o1','u-early','owner',1000)")
    _exec(conn, "INSERT INTO mt_memberships VALUES('o1','u-admin','admin',500)")
    assert admin_api._order_owner(conn, "o1") == "u-early"


def test_order_owner_missing_raises_404():
    conn = _conn()
    _memberships_table(conn)
    _exec(conn, "INSERT INTO mt_memberships VALUES('o1','u-admin','admin',500)")
    _expect_api_error(lambda: admin_api._order_owner(conn, "o1"), 404, "ORG_OWNER_NOT_FOUND")
    _expect_api_error(lambda: admin_api._order_owner(conn, "o-missing"), 404, "ORG_OWNER_NOT_FOUND")


# ---------------------------------------------------------------------------
# _gateway_keys_ready / _gateway_keys
# ---------------------------------------------------------------------------

def _gw_table(conn):
    _exec(conn, "CREATE TABLE gw_api_keys (id TEXT PRIMARY KEY, org_id TEXT,"
                " user_id TEXT, name TEXT, prefix TEXT, rpm INTEGER,"
                " revoked_at_ms INTEGER, created_at_ms INTEGER, last_used_at_ms INTEGER)")


def test_gateway_keys_ready_false_without_table():
    conn = _conn()
    assert admin_api._gateway_keys_ready(conn, "sqlite") is False


def test_gateway_keys_ready_true_with_table():
    conn = _conn()
    _gw_table(conn)
    assert admin_api._gateway_keys_ready(conn, "sqlite") is True


def test_gateway_keys_ready_postgres_dialect_on_sqlite_returns_false():
    # postgres 分支查 to_regclass，sqlite 上抛错后被 except 吞掉返回 False。
    conn = _conn()
    _gw_table(conn)
    assert admin_api._gateway_keys_ready(conn, "postgres") is False


def test_gateway_keys_returns_newest_first_as_dicts():
    conn = _conn()
    _gw_table(conn)
    _exec(conn, "INSERT INTO gw_api_keys VALUES('k-old','o1','u1','old','pre',60,NULL,1000,NULL)")
    _exec(conn, "INSERT INTO gw_api_keys VALUES('k-new','o1','u1','new','pre',120,NULL,2000,NULL)")
    _exec(conn, "INSERT INTO gw_api_keys VALUES('k-other','o2','u9','x','pre',10,NULL,3000,NULL)")
    keys = admin_api._gateway_keys(conn, "o1")
    assert [row["id"] for row in keys] == ["k-new", "k-old"]
    assert keys[0]["rpm"] == 120
    assert keys[0]["prefix"] == "pre"
    assert set(keys[0].keys()) == set(admin_api.GATEWAY_KEY_COLUMNS.split(","))


def test_gateway_keys_empty_for_unknown_org():
    conn = _conn()
    _gw_table(conn)
    assert admin_api._gateway_keys(conn, "o-none") == []


# ---------------------------------------------------------------------------
# _current_quota_rows
# ---------------------------------------------------------------------------

def _quota_table(conn):
    _exec(conn, "CREATE TABLE mt_quota_balances (org_id TEXT, unit TEXT,"
                " period_start_ms INTEGER, period_end_ms INTEGER, granted INTEGER,"
                " consumed INTEGER, soft_limit INTEGER, hard_limit INTEGER,"
                " overage_policy TEXT)")


def test_current_quota_rows_window_and_order():
    conn = _conn()
    _quota_table(conn)
    # at=1500：token 周期 [1000,2000) 命中；edg_cache 已结束；旧周期未开始的不命中。
    _exec(conn, "INSERT INTO mt_quota_balances VALUES('o1','token',1000,2000,3000000,10,2400000,3000000,'block')")
    _exec(conn, "INSERT INTO mt_quota_balances VALUES('o1','edg_cache',1000,1200,100,0,80,100,'block')")
    _exec(conn, "INSERT INTO mt_quota_balances VALUES('o1','token',2000,3000,3000000,0,2400000,3000000,'block')")
    _exec(conn, "INSERT INTO mt_quota_balances VALUES('o2','token',1000,2000,5,0,4,5,'block')")
    rows = admin_api._current_quota_rows(conn, "o1", 1500)
    assert len(rows) == 1
    assert rows[0]["unit"] == "token"
    assert rows[0]["granted"] == 3000000
    assert rows[0]["consumed"] == 10


def test_current_quota_rows_boundaries():
    conn = _conn()
    _quota_table(conn)
    _exec(conn, "INSERT INTO mt_quota_balances VALUES('o1','token',1000,2000,7,0,5,7,'block')")
    # at == period_start_ms 命中（<=），at == period_end_ms 不命中（> 才算在周期内）。
    assert len(admin_api._current_quota_rows(conn, "o1", 1000)) == 1
    assert admin_api._current_quota_rows(conn, "o1", 2000) == []
    assert admin_api._current_quota_rows(conn, "o1", 999) == []


def test_current_quota_rows_ordered_by_unit():
    conn = _conn()
    _quota_table(conn)
    _exec(conn, "INSERT INTO mt_quota_balances VALUES('o1','token',1000,2000,7,0,5,7,'block')")
    _exec(conn, "INSERT INTO mt_quota_balances VALUES('o1','edg_cache',1000,2000,7,0,5,7,'block')")
    rows = admin_api._current_quota_rows(conn, "o1", 1500)
    assert [row["unit"] for row in rows] == ["edg_cache", "token"]


# ---------------------------------------------------------------------------
# _plan_or_404 / _plan_org_ids
# ---------------------------------------------------------------------------

def test_plan_or_404_returns_row():
    conn = _conn()
    _exec(conn, "CREATE TABLE mt_plans (code TEXT PRIMARY KEY, name TEXT)")
    _exec(conn, "INSERT INTO mt_plans VALUES('cloud_starter','Starter')")
    row = admin_api._plan_or_404(conn, "cloud_starter")
    assert row["code"] == "cloud_starter"
    assert row["name"] == "Starter"


def test_plan_or_404_missing_raises_404():
    conn = _conn()
    _exec(conn, "CREATE TABLE mt_plans (code TEXT PRIMARY KEY, name TEXT)")
    _expect_api_error(lambda: admin_api._plan_or_404(conn, "nope"), 404, "PLAN_NOT_FOUND")


def _plan_org_tables(conn):
    _orgs_table(conn)
    _exec(conn, "CREATE TABLE mt_entitlements (id TEXT PRIMARY KEY, org_id TEXT,"
                " plan_code TEXT, status TEXT, starts_at_ms INTEGER, ends_at_ms INTEGER)")
    _exec(conn, "CREATE TABLE mt_trials (id TEXT PRIMARY KEY, org_id TEXT,"
                " plan_code TEXT, status TEXT, starts_at_ms INTEGER, ends_at_ms INTEGER)")


def test_plan_org_ids_entitlement_and_trial_branches():
    conn = _conn()
    _plan_org_tables(conn)
    for org_id in ("o-ent", "o-trial", "o-both", "o-expired", "o-suspended", "o-inactive"):
        _exec(conn, "INSERT INTO mt_orgs VALUES(?,?,'active',100,100)", (org_id, org_id))
    _exec(conn, "UPDATE mt_orgs SET status='suspended' WHERE id='o-suspended'")
    _exec(conn, "INSERT INTO mt_entitlements VALUES('e1','o-ent','pro','active',1000,NULL)")
    _exec(conn, "INSERT INTO mt_trials VALUES('t1','o-trial','pro','active',1000,9999)")
    _exec(conn, "INSERT INTO mt_entitlements VALUES('e2','o-both','pro','active',1000,NULL)")
    _exec(conn, "INSERT INTO mt_trials VALUES('t2','o-both','pro','active',1000,9999)")
    # 权益已结束（ends_at_ms == at 不满足 ends > at）、组织挂起、权益非 active 均排除。
    _exec(conn, "INSERT INTO mt_entitlements VALUES('e3','o-expired','pro','active',1000,1500)")
    _exec(conn, "INSERT INTO mt_entitlements VALUES('e4','o-suspended','pro','active',1000,NULL)")
    _exec(conn, "INSERT INTO mt_entitlements VALUES('e5','o-inactive','pro','revoked',1000,NULL)")
    assert admin_api._plan_org_ids(conn, "pro", 1500) == ["o-both", "o-ent", "o-trial"]


def test_plan_org_ids_empty_when_no_match():
    conn = _conn()
    _plan_org_tables(conn)
    _exec(conn, "INSERT INTO mt_orgs VALUES('o1','Org','active',100,100)")
    assert admin_api._plan_org_ids(conn, "pro", 1500) == []


# ---------------------------------------------------------------------------
# _segment_org_ids
# ---------------------------------------------------------------------------

def _segment_tables(conn):
    _orgs_table(conn)
    _memberships_table(conn)
    _exec(conn, "CREATE TABLE mt_entitlements (id TEXT PRIMARY KEY, org_id TEXT,"
                " plan_code TEXT, status TEXT, starts_at_ms INTEGER, ends_at_ms INTEGER)")


def _segment_payload(**overrides):
    kwargs = {"org_status": "active"}
    kwargs.update(overrides)
    return admin_api.ResetCardBulkInput(**kwargs)


def test_segment_org_ids_status_filter():
    conn = _conn()
    _segment_tables(conn)
    _exec(conn, "INSERT INTO mt_orgs VALUES('o1','A','active',1000,1000)")
    _exec(conn, "INSERT INTO mt_orgs VALUES('o2','B','suspended',1000,1000)")
    assert admin_api._segment_org_ids(conn, _segment_payload(), 1500) == ["o1"]
    assert admin_api._segment_org_ids(
        conn, _segment_payload(org_status="any"), 1500) == ["o1", "o2"]
    assert admin_api._segment_org_ids(
        conn, _segment_payload(org_status="suspended"), 1500) == ["o2"]


def test_segment_org_ids_org_ids_and_created_window():
    conn = _conn()
    _segment_tables(conn)
    for org_id, created in (("o1", 1000), ("o2", 2000), ("o3", 3000)):
        _exec(conn, "INSERT INTO mt_orgs VALUES(?,?,'active',?,?)", (org_id, org_id, created, created))
    assert admin_api._segment_org_ids(
        conn, _segment_payload(org_ids=["o3", "o1"]), 1500) == ["o1", "o3"]
    assert admin_api._segment_org_ids(
        conn, _segment_payload(created_after_ms=2000), 1500) == ["o2", "o3"]
    assert admin_api._segment_org_ids(
        conn, _segment_payload(created_before_ms=2000), 1500) == ["o1", "o2"]
    # 上下界都是闭区间（>= / <=）。
    assert admin_api._segment_org_ids(
        conn, _segment_payload(created_after_ms=2000, created_before_ms=2000), 1500) == ["o2"]


def test_segment_org_ids_member_count_bounds():
    conn = _conn()
    _segment_tables(conn)
    for org_id in ("o1", "o2", "o3"):
        _exec(conn, "INSERT INTO mt_orgs VALUES(?,?,'active',1000,1000)", (org_id, org_id))
    for user in ("u1", "u2"):
        _exec(conn, "INSERT INTO mt_memberships VALUES('o1',?,'member',1000)", (user,))
    _exec(conn, "INSERT INTO mt_memberships VALUES('o2','u1','member',1000)")
    assert admin_api._segment_org_ids(
        conn, _segment_payload(member_count_min=2), 1500) == ["o1"]
    assert admin_api._segment_org_ids(
        conn, _segment_payload(member_count_max=1), 1500) == ["o2", "o3"]
    assert admin_api._segment_org_ids(
        conn, _segment_payload(member_count_min=1, member_count_max=1), 1500) == ["o2"]


def test_segment_org_ids_plan_codes_join():
    conn = _conn()
    _segment_tables(conn)
    for org_id in ("o1", "o2", "o3"):
        _exec(conn, "INSERT INTO mt_orgs VALUES(?,?,'active',1000,1000)", (org_id, org_id))
    _exec(conn, "INSERT INTO mt_entitlements VALUES('e1','o1','pro','active',1000,NULL)")
    _exec(conn, "INSERT INTO mt_entitlements VALUES('e2','o2','basic','active',1000,NULL)")
    _exec(conn, "INSERT INTO mt_entitlements VALUES('e3','o3','pro','active',1000,1500)")
    # o3 的权益在 at=1500 已结束（ends_at_ms > at 才算有效），o2 档位不符。
    assert admin_api._segment_org_ids(
        conn, _segment_payload(plan_codes=["pro"]), 1500) == ["o1"]


def test_segment_org_ids_limit_orgs():
    conn = _conn()
    _segment_tables(conn)
    for org_id in ("o1", "o2", "o3"):
        _exec(conn, "INSERT INTO mt_orgs VALUES(?,?,'active',1000,1000)", (org_id, org_id))
    assert admin_api._segment_org_ids(
        conn, _segment_payload(limit_orgs=2), 1500) == ["o1", "o2"]


# ---------------------------------------------------------------------------
# _grant_view
# ---------------------------------------------------------------------------

def _grant_row(conn, **overrides):
    row = {
        "id": "bulk-1", "idempotency_key": "key-1", "actor_id": "admin-1",
        "filter_json": '{"plan_codes":["pro"]}', "count_per_org": 2,
        "expires_at_ms": 9999, "reason": "运营发放", "status": "completed",
        "total_orgs": 3, "succeeded_orgs": 3, "failed_orgs": 0,
        "cards_issued": 6, "last_error": "", "created_at_ms": 1000,
        "updated_at_ms": 2000, "completed_at_ms": 2000,
    }
    row.update(overrides)
    cols = ",".join(row.keys())
    placeholders = ",".join("?" for _ in row)
    _exec(conn, f"INSERT INTO mt_reset_card_grants ({cols}) VALUES ({placeholders})",
          tuple(row.values()))
    return conn.execute("SELECT * FROM mt_reset_card_grants WHERE id=?", (row["id"],)).fetchone()


def test_grant_view_full_mapping():
    conn = _conn()
    _grant_tables(conn)
    view = admin_api._grant_view(_grant_row(conn))
    assert view["batch_id"] == "bulk-1"
    assert view["idempotency_key"] == "key-1"
    assert view["actor_id"] == "admin-1"
    assert view["filters"] == {"plan_codes": ["pro"]}
    assert view["count_per_org"] == 2
    assert view["expires_at_ms"] == 9999
    assert view["reason"] == "运营发放"
    assert view["status"] == "completed"
    assert (view["total_orgs"], view["succeeded_orgs"], view["failed_orgs"]) == (3, 3, 0)
    assert view["cards_issued"] == 6
    assert view["last_error"] == ""
    assert (view["created_at_ms"], view["updated_at_ms"], view["completed_at_ms"]) == (1000, 2000, 2000)


def test_grant_view_nulls_become_none_and_empty_filter():
    conn = _conn()
    _grant_tables(conn)
    view = admin_api._grant_view(_grant_row(
        conn, id="bulk-2", idempotency_key=None, filter_json=None,
        expires_at_ms=None, completed_at_ms=None))
    assert view["idempotency_key"] is None
    assert view["filters"] == {}
    assert view["expires_at_ms"] is None
    assert view["completed_at_ms"] is None


# ---------------------------------------------------------------------------
# _issue_grant_item / _run_grant_items / _record_grant_item_failure
# ---------------------------------------------------------------------------

def _issue_setup(conn):
    _orgs_table(conn)
    _grant_tables(conn)
    _exec(conn, "INSERT INTO mt_orgs VALUES('o1','Org','active',1000,1000)")


def test_issue_grant_item_fresh_issues_cards():
    conn = _conn()
    _issue_setup(conn)
    issued, count, status = admin_api._issue_grant_item(
        conn, grant_id="bulk-1", org_id="o1", count=2, reason="测试",
        actor="admin-1", expires_at=9999, at=1500)
    assert status == "issued"
    assert count == 2
    assert len(issued) == 2
    assert issued[0]["org_id"] == "o1"
    assert issued[0]["status"] == "issued"
    assert issued[0]["code_hint"] == issued[0]["code"][-4:]
    stored = conn.execute(
        "SELECT COUNT(*) AS n FROM mt_reset_cards WHERE org_id='o1' AND source_id='bulk-1'"
    ).fetchone()["n"]
    assert stored == 2


def test_issue_grant_item_skipped_when_already_issued():
    conn = _conn()
    _issue_setup(conn)
    # 历史批次重试：库里已有同一 source_id 的足量卡，不再生成第二批。
    for index in range(2):
        _exec(conn, "INSERT INTO mt_reset_cards (id,org_id,code_hash,code_hint,status,"
                    "source,source_id,source_index,reason,created_by,created_at_ms,"
                    "expires_at_ms,redeemed_at_ms,redeemed_by)"
                    " VALUES(?, 'o1','h','hint','issued','admin-bulk','bulk-1',?,'r','a',1500,NULL,NULL,NULL)",
              (f"c{index}", index))
    issued, count, status = admin_api._issue_grant_item(
        conn, grant_id="bulk-1", org_id="o1", count=2, reason="测试",
        actor="admin-1", expires_at=None, at=1500)
    assert (issued, count, status) == ([], 2, "skipped")
    stored = conn.execute("SELECT COUNT(*) AS n FROM mt_reset_cards").fetchone()["n"]
    assert stored == 2


def test_issue_grant_item_count_zero_is_skipped_not_validated():
    # count=0 时 existing(0) >= count(0) 先命中 skipped，rewards 的 1-100 校验走不到。
    conn = _conn()
    _issue_setup(conn)
    issued, count, status = admin_api._issue_grant_item(
        conn, grant_id="bulk-1", org_id="o1", count=0, reason="测试",
        actor="admin-1", expires_at=None, at=1500)
    assert (issued, count, status) == ([], 0, "skipped")


def test_issue_grant_item_unknown_org_raises_404():
    conn = _conn()
    _issue_setup(conn)
    _expect_api_error(
        lambda: admin_api._issue_grant_item(
            conn, grant_id="bulk-1", org_id="o-missing", count=1, reason="测试",
            actor="admin-1", expires_at=None, at=1500),
        404, "ORG_NOT_FOUND")


def test_issue_grant_item_count_over_100_raises_422():
    conn = _conn()
    _issue_setup(conn)
    _expect_api_error(
        lambda: admin_api._issue_grant_item(
            conn, grant_id="bulk-1", org_id="o1", count=101, reason="测试",
            actor="admin-1", expires_at=None, at=1500),
        422, "RESET_CARD_COUNT_INVALID")


def _grant_dict(**overrides):
    grant = {"id": "bulk-1", "count_per_org": 1, "expires_at_ms": None,
             "reason": "批量发放"}
    grant.update(overrides)
    return grant


def test_run_grant_items_happy_path():
    conn = _conn()
    _issue_setup(conn)
    _exec(conn, "INSERT INTO mt_orgs VALUES('o2','Org2','active',1000,1000)")
    groups, total = admin_api._run_grant_items(
        conn, grant=_grant_dict(), org_ids=["o1", "o2"], actor="admin-1", at=1500)
    assert total == 2
    assert [group["org_id"] for group in groups] == ["o1", "o2"]
    assert len(groups[0]["cards"]) == 1
    rows = conn.execute(
        "SELECT org_id,status,attempts,cards_issued FROM mt_reset_card_grant_items ORDER BY org_id"
    ).fetchall()
    assert [(row["org_id"], row["status"], row["attempts"], row["cards_issued"]) for row in rows] == [
        ("o1", "issued", 1, 1), ("o2", "issued", 1, 1)]


def test_run_grant_items_skips_already_issued_item():
    conn = _conn()
    _issue_setup(conn)
    _exec(conn, "INSERT INTO mt_reset_card_grant_items VALUES('bulk-1','o1','issued',1,1,'','',1500)")
    groups, total = admin_api._run_grant_items(
        conn, grant=_grant_dict(), org_ids=["o1"], actor="admin-1", at=1600)
    assert (groups, total) == ([], 0)
    stored = conn.execute("SELECT COUNT(*) AS n FROM mt_reset_cards").fetchone()["n"]
    assert stored == 0


def test_run_grant_items_failure_isolated_per_org():
    conn = _conn()
    _issue_setup(conn)
    # o-missing 不存在：该组织记 failed，其他组织照常发卡，整批不中断。
    groups, total = admin_api._run_grant_items(
        conn, grant=_grant_dict(), org_ids=["o-missing", "o1"], actor="admin-1", at=1500)
    assert total == 1
    assert [group["org_id"] for group in groups] == ["o1"]
    failed = conn.execute(
        "SELECT status,attempts,error_code FROM mt_reset_card_grant_items WHERE org_id='o-missing'"
    ).fetchone()
    assert failed["status"] == "failed"
    assert failed["attempts"] == 1
    assert failed["error_code"] == "ORG_NOT_FOUND"


def test_run_grant_items_empty_reason_defaults():
    conn = _conn()
    _issue_setup(conn)
    groups, total = admin_api._run_grant_items(
        conn, grant=_grant_dict(reason=""), org_ids=["o1"], actor="admin-1", at=1500)
    assert total == 1
    reason = conn.execute(
        "SELECT reason FROM mt_reset_cards WHERE org_id='o1'").fetchone()["reason"]
    assert reason == "后台按群体发放"


def test_record_grant_item_failure_inserts_then_increments():
    conn = _conn()
    _grant_tables(conn)
    admin_api._record_grant_item_failure(
        conn, grant_id="bulk-1", org_id="o1", code="ERR_A", message="first", at=1000)
    row = conn.execute(
        "SELECT * FROM mt_reset_card_grant_items WHERE grant_id='bulk-1'").fetchone()
    assert row["status"] == "failed"
    assert row["attempts"] == 1
    assert row["cards_issued"] == 0
    assert (row["error_code"], row["error_message"]) == ("ERR_A", "first")
    admin_api._record_grant_item_failure(
        conn, grant_id="bulk-1", org_id="o1", code="ERR_B", message="second", at=2000)
    row = conn.execute(
        "SELECT * FROM mt_reset_card_grant_items WHERE grant_id='bulk-1'").fetchone()
    assert row["attempts"] == 2
    assert (row["error_code"], row["error_message"]) == ("ERR_B", "second")
    assert row["updated_at_ms"] == 2000


# ---------------------------------------------------------------------------
# _refresh_grant_status
# ---------------------------------------------------------------------------

def _refresh_setup(conn, items):
    _grant_tables(conn)
    _exec(conn, "INSERT INTO mt_reset_card_grants (id,idempotency_key,actor_id,filter_json,"
                "count_per_org,expires_at_ms,reason,status,total_orgs,succeeded_orgs,"
                "failed_orgs,cards_issued,last_error,created_at_ms,updated_at_ms,completed_at_ms)"
                " VALUES('bulk-1',NULL,'admin-1','{}',1,NULL,'r','running',0,0,0,0,'',1000,1000,NULL)")
    for org_id, status, cards, code, message in items:
        _exec(conn, "INSERT INTO mt_reset_card_grant_items VALUES('bulk-1',?,?,?,?,?,?,1500)",
              (org_id, status, 1, cards, code, message))


def test_refresh_grant_status_completed():
    conn = _conn()
    _refresh_setup(conn, [("o1", "issued", 2, "", ""), ("o2", "issued", 1, "", "")])
    summary = admin_api._refresh_grant_status(conn, "bulk-1", 2000)
    assert summary == {"status": "completed", "total_orgs": 2, "succeeded_orgs": 2,
                       "failed_orgs": 0, "cards_issued": 3}
    row = conn.execute("SELECT * FROM mt_reset_card_grants WHERE id='bulk-1'").fetchone()
    assert row["status"] == "completed"
    assert row["last_error"] == ""
    assert row["completed_at_ms"] == 2000


def test_refresh_grant_status_partial_with_last_error():
    conn = _conn()
    _refresh_setup(conn, [("o1", "issued", 1, "", ""),
                          ("o2", "failed", 0, "ORG_NOT_FOUND", "组织 o2 不存在")])
    summary = admin_api._refresh_grant_status(conn, "bulk-1", 2000)
    assert summary["status"] == "partial"
    assert (summary["succeeded_orgs"], summary["failed_orgs"]) == (1, 1)
    row = conn.execute("SELECT last_error FROM mt_reset_card_grants WHERE id='bulk-1'").fetchone()
    assert row["last_error"] == "ORG_NOT_FOUND: 组织 o2 不存在"


def test_refresh_grant_status_all_failed():
    conn = _conn()
    _refresh_setup(conn, [("o1", "failed", 0, "ERR", "boom")])
    summary = admin_api._refresh_grant_status(conn, "bulk-1", 2000)
    assert summary["status"] == "failed"
    assert summary["total_orgs"] == 1


def test_refresh_grant_status_no_items_is_completed_zero():
    conn = _conn()
    _refresh_setup(conn, [])
    summary = admin_api._refresh_grant_status(conn, "bulk-1", 2000)
    assert summary == {"status": "completed", "total_orgs": 0, "succeeded_orgs": 0,
                       "failed_orgs": 0, "cards_issued": 0}


# ---------------------------------------------------------------------------
# _bonus_view / _validate_bonus_window
# ---------------------------------------------------------------------------

def _bonus_table(conn, with_optional=True):
    extra = ", stackable INTEGER, per_user_limit INTEGER" if with_optional else ""
    _exec(conn, "CREATE TABLE mt_recharge_bonuses (id TEXT PRIMARY KEY, name TEXT,"
                " min_amount_minor INTEGER, bonus_stars INTEGER, bonus_cards INTEGER,"
                " starts_at_ms INTEGER, ends_at_ms INTEGER, active INTEGER,"
                f" priority INTEGER, note TEXT{extra}, created_at_ms INTEGER, updated_at_ms INTEGER)")


def _bonus_row(conn, **overrides):
    row = {"id": "b1", "name": "充 100 送 10 星", "min_amount_minor": 10000,
           "bonus_stars": 10, "bonus_cards": 1, "starts_at_ms": 1000,
           "ends_at_ms": 2000, "active": 1, "priority": 5, "note": "备注",
           "stackable": 1, "per_user_limit": 3, "created_at_ms": 1000,
           "updated_at_ms": 1500}
    row.update(overrides)
    cols = ",".join(row.keys())
    placeholders = ",".join("?" for _ in row)
    _exec(conn, f"INSERT INTO mt_recharge_bonuses ({cols}) VALUES ({placeholders})",
          tuple(row.values()))
    return conn.execute("SELECT * FROM mt_recharge_bonuses WHERE id=?", (row["id"],)).fetchone()


def test_bonus_view_full_mapping():
    conn = _conn()
    _bonus_table(conn)
    view = admin_api._bonus_view(_bonus_row(conn), redeemed_count=7)
    assert view == {"id": "b1", "name": "充 100 送 10 星", "min_amount_minor": 10000,
                    "bonus_stars": 10, "bonus_cards": 1, "starts_at_ms": 1000,
                    "ends_at_ms": 2000, "active": True, "priority": 5, "note": "备注",
                    "stackable": True, "per_user_limit": 3,
                    "created_at_ms": 1000, "updated_at_ms": 1500, "redeemed_count": 7}


def test_bonus_view_without_redeemed_count_and_inactive():
    conn = _conn()
    _bonus_table(conn)
    view = admin_api._bonus_view(_bonus_row(conn, active=0, stackable=0))
    assert "redeemed_count" not in view
    assert view["active"] is False
    assert view["stackable"] is False


def test_bonus_view_legacy_row_without_optional_columns():
    # 旧表没有 stackable / per_user_limit 列时取缺省 False / 0。
    conn = _conn()
    _bonus_table(conn, with_optional=False)
    _exec(conn, "INSERT INTO mt_recharge_bonuses (id,name,min_amount_minor,bonus_stars,"
                "bonus_cards,starts_at_ms,ends_at_ms,active,priority,note,"
                "created_at_ms,updated_at_ms)"
                " VALUES('b1','充 100 送 10 星',10000,10,1,1000,2000,1,5,'备注',1000,1500)")
    row = conn.execute("SELECT * FROM mt_recharge_bonuses WHERE id='b1'").fetchone()
    view = admin_api._bonus_view(row)
    assert view["stackable"] is False
    assert view["per_user_limit"] == 0


def _bonus_payload(**overrides):
    kwargs = {"name": "充 100 送星", "min_amount_minor": 10000, "bonus_stars": 10,
              "bonus_cards": 0, "starts_at_ms": 1000, "ends_at_ms": 2000}
    kwargs.update(overrides)
    return admin_api.RechargeBonusInput(**kwargs)


def test_validate_bonus_window_valid():
    assert admin_api._validate_bonus_window(_bonus_payload()) is None
    # 只送重置卡（stars=0）同样合法。
    assert admin_api._validate_bonus_window(
        _bonus_payload(bonus_stars=0, bonus_cards=2)) is None


def test_validate_bonus_window_end_not_after_start():
    _expect_api_error(
        lambda: admin_api._validate_bonus_window(
            _bonus_payload(starts_at_ms=2000, ends_at_ms=2000)),
        422, "BONUS_WINDOW_INVALID")
    _expect_api_error(
        lambda: admin_api._validate_bonus_window(
            _bonus_payload(starts_at_ms=3000, ends_at_ms=2000)),
        422, "BONUS_WINDOW_INVALID")


def test_validate_bonus_window_both_rewards_zero():
    _expect_api_error(
        lambda: admin_api._validate_bonus_window(
            _bonus_payload(bonus_stars=0, bonus_cards=0)),
        422, "BONUS_EMPTY")


# ---------------------------------------------------------------------------
# 未覆盖（需 HTTP 层 / Database / 外部服务，硬测无意义）：
# - database() / payment_service()：需 Request + app.state.settings。
# - 全部 50 个路由 handler（overview、list_orgs、org_detail、admin_users、
#   admin_update_user_profile、org_tier、org_devices、revoke_org_device、
#   org_ledger、quota_adjust、update_rpm、topup、adjust、list_orders、
#   order_detail、create_order、sandbox_pay、refund_order、
#   refund_order_partial、unlock_login_limit、admin_verify_email、
#   transfer_org_owner、remove_org_member、revoke_reset_card、cancel_order、
#   list_coupons、create_coupon、disable_coupon、quote_coupons、list_trials、
#   create_trial、revoke_trial、expire_trials、feature_catalog、
#   feature_effective、grant_feature、revoke_feature、list_referrals、
#   reconcile、list_plans、update_plan、audit、grant_plan_period_cards、
#   run_due_period_cards、bulk_grant_reset_cards、list_reset_card_grants、
#   get_reset_card_grant、retry_reset_card_grant、list_recharge_bonuses、
#   create_recharge_bonus、update_recharge_bonus、set_recharge_bonus_active、
#   list_recharge_bonus_redemptions、delete_recharge_bonus）：
#   均以 Request/Depends(require_roles)/Database 为入口，且大量调用
#   PaymentService / QuotaService / accounts / coupons / features /
#   referrals / receipts / tier_gate / trials / rewards 等真实服务，
#   只能在 Windows 真实 pytest 环境用 TestClient + 真实迁移库联调。
# ---------------------------------------------------------------------------
