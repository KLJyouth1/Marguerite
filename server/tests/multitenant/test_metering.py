from __future__ import annotations

import pytest

from app.errors import ApiError
from app.multitenant.quota import QuotaService

from .test_quota import DECEMBER_START, grant


def test_four_metering_states_preserve_unknown_and_never_fake_billing(db):
    identity = grant(db, "metering@example.invalid")
    service = QuotaService(db)
    for index, state in enumerate(("UNMETERED", "NOT_EVALUATED", "NATIVE_NO_DECISION")):
        result = service.consume(
            identity["user"]["id"], identity["org"]["id"], "token", None, f"observation-{index}",
            now_ms=DECEMBER_START - 8_000, metering_state=state,
        )
        assert result["billed"] is False
        assert result["effect"] == state

    with db.connection() as connection:
        balance = connection.execute(
            "SELECT granted,consumed FROM mt_quota_balances WHERE org_id=? AND unit='token'", (identity["org"]["id"],)
        ).fetchone()
        rows = connection.execute(
            "SELECT state,usage_amount,saved_amount,host_known_model_tool_rounds FROM mt_metering_ledger WHERE org_id=? ORDER BY created_at_ms,source_id",
            (identity["org"]["id"],),
        ).fetchall()
    # 注册试用 300_000 与购买的 cloud_starter 3_000_000 在首月叠加。
    assert tuple(balance) == (3_300_000, 0)
    assert len(rows) == 3
    assert all(tuple(row)[1:] == (None, None, None) for row in rows)

    report = service.report(identity["org"]["id"], "token")
    assert report["unmetered_events"] == 1
    assert report["savings_display"] == "UNKNOWN_PARTIAL_COVERAGE"


def test_checkpoint_replay_and_nonproduction_traffic_do_not_inflate_production_savings(db):
    identity = grant(db, "checkpoint@example.invalid")
    service = QuotaService(db)
    first = service.consume(
        identity["user"]["id"], identity["org"]["id"], "token", 5, "checkpoint-usage",
        now_ms=DECEMBER_START - 8_000, saved_amount=3, host_known_model_tool_rounds=2,
        checkpoint_id="checkpoint-1",
    )
    replay = service.consume(
        identity["user"]["id"], identity["org"]["id"], "token", 5, "checkpoint-usage",
        now_ms=DECEMBER_START - 8_000, saved_amount=3, host_known_model_tool_rounds=2,
        checkpoint_id="checkpoint-1",
    )
    assert first["billed"] is True
    assert replay["duplicate"] is True

    service.consume(
        identity["user"]["id"], identity["org"]["id"], "token", 1, "asset-download-usage",
        now_ms=DECEMBER_START - 8_000, traffic_class="asset_download",
        host_known_model_tool_rounds=None,
    )
    report = service.report(identity["org"]["id"], "token")
    assert report["usage_amount"] == 5
    assert report["saved_amount"] == 3
    assert report["savings_display"] == 3
    assert report["host_known_model_tool_rounds"] == 2
    with db.connection() as connection:
        assert connection.execute("SELECT COUNT(*) FROM mt_metering_ledger WHERE source_id='checkpoint-1'").fetchone()[0] == 1
        assert connection.execute("SELECT consumed FROM mt_quota_balances WHERE org_id=? AND unit='token'", (identity["org"]["id"],)).fetchone()[0] == 6


def test_replay_cannot_rewrite_savings_or_metering_state(db):
    identity = grant(db, "replay-conflict@example.invalid")
    service = QuotaService(db)
    service.consume(
        identity["user"]["id"], identity["org"]["id"], "token", 5, "checkpoint-usage",
        now_ms=DECEMBER_START - 8_000, saved_amount=3, host_known_model_tool_rounds=2,
        checkpoint_id="checkpoint-1",
    )
    with pytest.raises(ApiError) as caught:
        service.consume(
            identity["user"]["id"], identity["org"]["id"], "token", 5, "checkpoint-usage",
            now_ms=DECEMBER_START - 8_000, saved_amount=4, host_known_model_tool_rounds=2,
            checkpoint_id="checkpoint-1",
        )
    assert caught.value.code == "IDEMPOTENCY_CONFLICT"

    service.consume(
        identity["user"]["id"], identity["org"]["id"], "token", None, "unknown-usage",
        now_ms=DECEMBER_START - 8_000, metering_state="UNMETERED",
    )
    with pytest.raises(ApiError):
        service.consume(
            identity["user"]["id"], identity["org"]["id"], "token", None, "unknown-usage",
            now_ms=DECEMBER_START - 8_000, metering_state="NATIVE_NO_DECISION",
        )
    assert service.report(identity["org"]["id"], "token")["saved_amount"] == 3


def test_host_rounds_are_not_assumed_when_caller_omits_them(db):
    identity = grant(db, "host-rounds@example.invalid")
    service = QuotaService(db)
    service.consume(
        identity["user"]["id"], identity["org"]["id"], "token", 1, "ordinary-usage",
        now_ms=DECEMBER_START - 8_000,
    )
    assert service.report(identity["org"]["id"], "token")["host_known_model_tool_rounds"] == 0
