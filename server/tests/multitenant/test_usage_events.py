from __future__ import annotations

from datetime import datetime, timedelta, timezone
from pathlib import Path

import pytest

from app.errors import ApiError
from app.multitenant import db as db_module
from app.multitenant.db import Database
from app.multitenant.quota import QuotaService
from app.multitenant.usage_events import CATEGORIES, classify, query_events

from .conftest import register

AT = int(datetime(2026, 12, 15, 12, 0, tzinfo=timezone(timedelta(hours=8))).timestamp() * 1000)
PERIOD_START = int(datetime(2026, 12, 1, 0, 0, tzinfo=timezone(timedelta(hours=8))).timestamp() * 1000)
OLD_AT = int(datetime(2026, 11, 15, 12, 0, tzinfo=timezone(timedelta(hours=8))).timestamp() * 1000)


def _identity(db, email="usage-events@example.invalid", at_ms=AT):
    return register(db, email, at_ms=at_ms)


def _consume(db, identity, usage_id, amount=100, *, at_ms=AT, event=None, user_id=None, org_id=None):
    return QuotaService(db).consume(
        user_id or identity["user"]["id"], org_id or identity["org"]["id"],
        "token", amount, usage_id, now_ms=at_ms, event=event,
    )


def _membership(db, org_id, user_id, role="member"):
    with db.transaction() as connection:
        connection.execute(
            "INSERT INTO mt_memberships(org_id,user_id,role,created_at_ms) VALUES(?,?,?,?)",
            (org_id, user_id, role, AT),
        )


def _second_user(db, email="usage-member@example.invalid"):
    return _identity(db, email, at_ms=AT)


def test_category_priority_is_task_then_mcp_then_conversation():
    assert classify(
        "conversation", task_id="task-1", mcp_server="server-1", session_id="session-1"
    )[0] == "task"
    assert classify(
        "conversation", mcp_server="server-1", session_id="session-1"
    )[0] == "mcp"
    assert classify("task", session_id="session-1")[0] == "task"
    assert classify("conversation", session_id="session-1")[0] == "conversation"
    assert classify("other")[0] == "other"
    assert classify(None)[0] == "unclassified"
    assert set(CATEGORIES) == {"conversation", "task", "mcp", "other", "unclassified"}


def test_fixed_events_persist_audit_fields_and_query_filters(db):
    identity = _identity(db)
    org_id, user_id = identity["org"]["id"], identity["user"]["id"]
    fixtures = [
        ("conversation", "req-conv", "deepseek-flash", {"session_id": "session-1", "prompt_tokens": 60, "completion_tokens": 40}),
        ("task", "req-task", "deepseek-flash", {"task_id": "task-1", "run_id": "run-1", "credits": 3}),
        ("mcp", "req-mcp", "unknown-video-model", {"mcp_server": "filesystem", "tool_name": "read_file", "amount_minor": 125, "currency": "CNY"}),
        ("other", "req-other", None, {"context_source": "other", "credits": 1}),
        ("unclassified", None, None, {}),
    ]
    for index, (name, request_id, model, extra) in enumerate(fixtures, start=1):
        event = {
            "request_id": request_id,
            "provider": "fixed-provider",
            "model": model,
            "occurred_at_ms": AT + index,
            **extra,
        }
        _consume(db, identity, f"usage-{name}", 100 + index, event=event)

    with db.connection() as connection:
        rows = connection.execute(
            "SELECT * FROM mt_usage_events WHERE org_id=? ORDER BY request_id", (org_id,)
        ).fetchall()
        assert len(rows) == 5
        assert all(row["traffic_class"] == "production" for row in rows)
        by_request = {row["request_id"]: row for row in rows if row["request_id"]}
        assert by_request["req-task"]["category"] == "task"
        assert by_request["req-task"]["task_id"] == "task-1"
        assert by_request["req-task"]["run_id"] == "run-1"
        assert by_request["req-mcp"]["category"] == "mcp"
        assert by_request["req-mcp"]["tool_name"] == "read_file"
        assert by_request["req-conv"]["session_id"] == "session-1"
        assert by_request["req-conv"]["provider"] == "fixed-provider"
        assert by_request["req-other"]["model"] is None
        assert by_request["req-other"]["model_status"] == "missing"
        assert by_request["req-mcp"]["model_status"] == "unknown"
        assert by_request["req-mcp"]["pricing_status"] == "reported"

        payload = query_events(connection, user_id=user_id, org_id=org_id, period="2026-12")
        assert payload["totals"]["event_count"] == 5
        assert payload["totals"]["known_usage_amount"] == 515
        assert payload["totals"]["usage_amount"] == 515
        assert payload["totals"]["total_tokens"] is None
        assert payload["totals"]["known_total_tokens"] is None
        assert payload["totals"]["amount_minor"] is None
        assert payload["totals"]["amount_reason"] == "one_or_more_events_have_no_reported_amount"
        assert {item["category"]: item["event_count"] for item in payload["categories"]} == {
            "conversation": 1, "mcp": 1, "other": 1, "task": 1, "unclassified": 1,
        }
        assert payload["data_quality"]["missing_model_events"] == 2
        assert payload["data_quality"]["unknown_model_events"] == 1

        task = query_events(connection, user_id=user_id, org_id=org_id, category="task", period="2026-12")
        assert task["totals"]["event_count"] == 1
        assert task["events"][0]["request_id"] == "req-task"
        assert task["events"][0]["task_id"] == "task-1"

        model = query_events(connection, user_id=user_id, org_id=org_id, model="deepseek-flash", period="2026-12")
        assert model["totals"]["event_count"] == 2
        assert {event["category"] for event in model["events"]} == {"conversation", "task"}

        by_time = query_events(
            connection, user_id=user_id, org_id=org_id,
            start_ms=AT + 2, end_ms=AT + 4,
        )
        assert [event["request_id"] for event in by_time["events"]] == ["req-mcp", "req-task"]

        old = query_events(connection, user_id=user_id, org_id=org_id, period="2026-11")
        assert old["totals"] is None and old["events"] == []


def test_request_replay_is_idempotent_and_conflicting_facts_fail(db):
    identity = _identity(db)
    event = {"request_id": "req-replay", "model": "deepseek-flash", "category": "conversation"}
    first = _consume(db, identity, "usage-replay", 123, event=event)
    second = _consume(db, identity, "usage-replay", 123, at_ms=AT + 1, event=event)
    assert first["duplicate"] is False and second["duplicate"] is True
    with db.connection() as connection:
        assert connection.execute("SELECT COUNT(*) FROM mt_usage_events").fetchone()[0] == 1
        assert connection.execute("SELECT consumed FROM mt_quota_balances").fetchone()[0] == 123

    with pytest.raises(ApiError) as caught:
        _consume(db, identity, "usage-other", 123, event=event)
    assert caught.value.code == "REQUEST_ID_REPLAY_CONFLICT"
    with db.connection() as connection:
        assert connection.execute("SELECT COUNT(*) FROM mt_metering_ledger").fetchone()[0] == 1

    with pytest.raises(ApiError) as changed:
        _consume(db, identity, "usage-replay", 123, event={**event, "model": "other-model"})
    assert changed.value.code == "IDEMPOTENCY_CONFLICT"

    # 同一上游 request 在新账期重放：必须在 ensure_period/再次扣减前命中
    # 跨账期 request_id，不能产生第二条配额消耗。
    next_month = AT + 32 * 86_400_000
    cross_period = _consume(db, identity, "usage-replay", 123, at_ms=next_month, event=event)
    assert cross_period["duplicate"] is True
    with db.connection() as connection:
        assert connection.execute(
            "SELECT COUNT(*) FROM mt_quota_ledger WHERE source_type='usage' AND source_id='usage-replay'"
        ).fetchone()[0] == 1
        assert connection.execute("SELECT COUNT(*) FROM mt_usage_events").fetchone()[0] == 1

    unmetered_event = {"request_id": "req-unmetered-replay", "category": "mcp"}
    first_unmetered = QuotaService(db).consume(
        identity["user"]["id"], identity["org"]["id"], "token", None,
        "usage-unmetered-replay", now_ms=AT, metering_state="UNMETERED",
        event=unmetered_event,
    )
    replay_unmetered = QuotaService(db).consume(
        identity["user"]["id"], identity["org"]["id"], "token", None,
        "usage-unmetered-replay", now_ms=next_month, metering_state="UNMETERED",
        event=unmetered_event,
    )
    assert first_unmetered["duplicate"] is False and replay_unmetered["duplicate"] is True
    with db.connection() as connection:
        assert connection.execute(
            "SELECT COUNT(*) FROM mt_metering_ledger WHERE source_id='usage-unmetered-replay'"
        ).fetchone()[0] == 1
        assert connection.execute(
            "SELECT COUNT(*) FROM mt_usage_events WHERE request_id='req-unmetered-replay'"
        ).fetchone()[0] == 1


def test_member_scope_owner_scope_cross_org_and_user_filter(db):
    owner = _identity(db, "usage-owner@example.invalid")
    member = _second_user(db, "usage-member-two@example.invalid")
    outsider = _second_user(db, "usage-outsider@example.invalid")
    org_id = owner["org"]["id"]
    _membership(db, org_id, member["user"]["id"], "member")
    _consume(db, owner, "usage-owner-event", 100, event={"request_id": "req-owner"})
    _consume(db, member, "usage-member-event", 200, event={"request_id": "req-member"}, org_id=org_id)

    with db.connection() as connection:
        own = query_events(connection, user_id=member["user"]["id"], org_id=org_id)
        assert own["totals"]["event_count"] == 1
        assert own["events"][0]["request_id"] == "req-member"
        admin = query_events(connection, user_id=owner["user"]["id"], org_id=org_id)
        assert admin["totals"]["event_count"] == 2
        assert admin["totals"]["known_usage_amount"] == 300
        with pytest.raises(ApiError) as forbidden:
            query_events(
                connection, user_id=member["user"]["id"], org_id=org_id,
                user_filter=owner["user"]["id"],
            )
        assert forbidden.value.status_code == 403
        with pytest.raises(ApiError) as missing:
            query_events(connection, user_id=outsider["user"]["id"], org_id=org_id)
        assert missing.value.status_code == 404 and missing.value.code == "ORG_NOT_FOUND"


def test_historical_metering_backfill_is_unclassified_and_never_zero(db):
    identity = _identity(db)
    org_id, user_id = identity["org"]["id"], identity["user"]["id"]
    with db.transaction() as connection:
        connection.execute(
            """INSERT INTO mt_metering_ledger
            (id,org_id,unit,period_start_ms,state,traffic_class,source_id,usage_amount,
             saved_amount,host_known_model_tool_rounds,created_at_ms)
            VALUES('legacy-meter',?,'token',?,'METERED','production','legacy-source',77,NULL,NULL,?)""",
            (org_id, PERIOD_START, OLD_AT),
        )
    # 版本迁移的历史回填只在 016 首次应用时执行；这里单独重放其 INSERT
    # SELECT，验证唯一键与重复执行边界，不把它误称为再次执行完整迁移。
    migration = (Path(__file__).resolve().parents[2]
                 / "app" / "multitenant" / "migrations" / "016_usage_event_detail.sql")
    from app.multitenant.db import _statements
    statements = list(_statements(migration))
    backfill = statements[-1]
    with db.transaction() as connection:
        connection.execute(backfill)
        connection.execute(backfill)
        row = connection.execute(
            "SELECT * FROM mt_usage_events WHERE source_id='legacy-source'"
        ).fetchone()
        assert row["category"] == "unclassified"
        assert row["category_reason"] == "historical_ledger_without_business_context"
        assert row["model"] is None and row["request_id"] is None
        assert row["user_id"] is None
        assert row["occurred_at_source"] == "historical_ledger"
        assert row["usage_amount"] == 77
        assert row["amount_minor"] is None and row["credits"] is None

        payload = query_events(connection, user_id=user_id, org_id=org_id, period="2026-12")
        # 历史行属于 12 月账期，但发生时间为 11 月；按账期可查，按 12 月
        # occurred_at 时间范围则不能把它误算成 12 月新事件。
        assert payload["totals"]["known_usage_amount"] == 77
        by_event_time = query_events(
            connection, user_id=user_id, org_id=org_id, start_ms=AT - 1, end_ms=AT + 1,
        )
        assert by_event_time["totals"] is None


def test_amounts_are_grouped_by_currency_and_unknown_share_is_not_zero(db):
    identity = _identity(db)
    _consume(db, identity, "usage-cny", 100, event={
        "request_id": "req-cny", "category": "conversation",
        "amount_minor": 100, "currency": "CNY", "credits": 2,
    })
    _consume(db, identity, "usage-usd", 200, event={
        "request_id": "req-usd", "category": "task",
        "amount_minor": 50, "currency": "USD", "credits": 1,
    })
    with db.connection() as connection:
        payload = query_events(connection, user_id=identity["user"]["id"], period="2026-12")
        assert payload["totals"]["amount_minor"] is None
        assert payload["totals"]["known_amount_minor"] is None
        assert payload["totals"]["amount_reason"] == "multiple_currencies_use_known_by_currency"
        assert payload["totals"]["amounts"]["known_by_currency"] == [
            {"currency": "CNY", "known_amount_minor": 100, "amount_known_events": 1},
            {"currency": "USD", "known_amount_minor": 50, "amount_known_events": 1},
        ]

    # 直接造一条 usage_amount 未知的非计量事件；它没有已知占比分母，
    # 不能把未知分类显示成 0%。
    with db.transaction() as connection:
        connection.execute(
            """INSERT INTO mt_metering_ledger
            (id,org_id,unit,period_start_ms,state,traffic_class,source_id,usage_amount,
             saved_amount,host_known_model_tool_rounds,created_at_ms)
            VALUES('unmetered-meter',?,'token',?,'UNMETERED','production','unmetered-source',
                   NULL,NULL,NULL,?)""",
            (identity["org"]["id"], PERIOD_START, AT),
        )
    QuotaService(db).consume(
        identity["user"]["id"], identity["org"]["id"], "token", None,
        "usage-unmetered", now_ms=AT, metering_state="UNMETERED",
        event={"category": "mcp", "tool_name": "unknown-tool"},
    )
    with db.connection() as connection:
        payload = query_events(connection, user_id=identity["user"]["id"], period="2026-12")
        assert payload["totals"]["usage_amount"] is None
        assert payload["totals"]["usage_coverage"] == "partial"
        mcp = next(item for item in payload["categories"] if item["category"] == "mcp")
        assert mcp["share"]["basis_points"] is None
        assert mcp["share"]["denominator"] == 300
        assert mcp["usage_amount"] is None
        assert mcp["amount_minor"] is None
        assert mcp["usage_coverage"] == "none"
        assert mcp["amount_coverage"] == "none"


def test_migration_016_upgrades_from_015_and_preserves_ledger(tmp_path):
    path = tmp_path / "upgrade-015.db"
    database = Database(f"sqlite:///{path.as_posix()}")
    original = db_module.MIGRATIONS
    original_append_only = db_module.APPEND_ONLY_TABLES
    try:
        # 016 之前的版本集合（含与本次无关的既有 ERP 迁移）；只裁剪 016，
        # 避免为构造历史库手工复制整套 DDL。
        db_module.MIGRATIONS = tuple(item for item in original if item[0] != "016_usage_event_detail")
        db_module.APPEND_ONLY_TABLES = tuple(
            table for table in original_append_only if table != "mt_usage_events"
        )
        database.migrate()
        import sqlite3
        from app.ecosystem.db import migrate_ecosystem
        with sqlite3.connect(path) as raw:
            migrate_ecosystem(raw)
        # 016 的代码级写入缝尚未启用；直接构造旧版本已有的计量/配额事实，
        # 不通过修改过的 QuotaService 写新明细表。
        at_before = AT
        start_before = PERIOD_START
        user_id = "legacy-user"
        org_id = "legacy-org"
        with database.transaction() as connection:
            connection.execute(
                "INSERT INTO mt_users(id,email,password_hash,status,created_at_ms,updated_at_ms) "
                "VALUES(?,?,'not-used','active',?,?)",
                (user_id, "legacy-upgrade@example.invalid", at_before, at_before),
            )
            connection.execute(
                "INSERT INTO mt_orgs(id,name,status,created_at_ms,updated_at_ms) VALUES(?,?,'active',?,?)",
                (org_id, "Legacy Org", at_before, at_before),
            )
            connection.execute(
                "INSERT INTO mt_memberships(org_id,user_id,role,created_at_ms) VALUES(?,?, 'owner',?)",
                (org_id, user_id, at_before),
            )
            connection.execute(
                """INSERT INTO mt_quota_balances
                (org_id,unit,period_start_ms,period_end_ms,granted,consumed,soft_limit,hard_limit,
                 overage_policy,updated_at_ms) VALUES(?, 'token',?,?,1000,77,1000,1000,'reject',?)""",
                (org_id, start_before, start_before + 31 * 86_400_000, at_before),
            )
            connection.execute(
                """INSERT INTO mt_quota_ledger
                (id,org_id,unit,period_start_ms,reason,source_type,source_id,granted_delta,
                 consumed_delta,delta,created_at_ms)
                VALUES('legacy-quota-consumption',?,'token',?,'consumption','usage',
                       'usage-before-016',0,77,-77,?)""",
                (org_id, start_before, at_before),
            )
            connection.execute(
                """INSERT INTO mt_metering_ledger
                (id,org_id,unit,period_start_ms,state,traffic_class,source_id,usage_amount,
                 saved_amount,host_known_model_tool_rounds,created_at_ms)
                VALUES('legacy-meter-before-016',?,'token',?,'METERED','production',
                       'usage-before-016',77,NULL,NULL,?)""",
                (org_id, start_before, at_before),
            )
        with database.connection() as connection:
            quota_before = [dict(row) for row in connection.execute(
                "SELECT * FROM mt_quota_ledger ORDER BY id"
            ).fetchall()]
            metering_before = [dict(row) for row in connection.execute(
                "SELECT * FROM mt_metering_ledger ORDER BY id"
            ).fetchall()]
            balance_before = dict(connection.execute(
                "SELECT * FROM mt_quota_balances"
            ).fetchone())
            assert connection.execute(
                "SELECT 1 FROM mt_schema_migrations WHERE version='016_usage_event_detail'"
            ).fetchone() is None

        db_module.MIGRATIONS = original
        database.migrate()
        database.migrate()
        with database.connection() as connection:
            assert connection.execute(
                "SELECT COUNT(*) FROM mt_schema_migrations WHERE version='016_usage_event_detail'"
            ).fetchone()[0] == 1
            assert connection.execute("SELECT COUNT(*) FROM mt_usage_events").fetchone()[0] == 1
            backfilled = connection.execute("SELECT * FROM mt_usage_events").fetchone()
            assert backfilled["category"] == "unclassified"
            assert backfilled["model"] is None and backfilled["request_id"] is None
            assert [dict(row) for row in connection.execute(
                "SELECT * FROM mt_quota_ledger ORDER BY id"
            ).fetchall()] == quota_before
            assert [dict(row) for row in connection.execute(
                "SELECT * FROM mt_metering_ledger ORDER BY id"
            ).fetchall()] == metering_before
            assert dict(connection.execute("SELECT * FROM mt_quota_balances").fetchone()) == balance_before
    finally:
        db_module.MIGRATIONS = original
        db_module.APPEND_ONLY_TABLES = original_append_only
        database.close()
