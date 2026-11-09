from __future__ import annotations

import sqlite3

import pytest

from app.multitenant.payments import PaymentService, SandboxProvider

from .conftest import register


def test_migration_is_repeatable_and_ledger_is_append_only(db):
    db.migrate()
    identity = register(db, "append-only@example.invalid")
    order = PaymentService(db, sandbox_secret="test-sandbox-secret").create_order(
        user_id=identity["user"]["id"], org_id=identity["org"]["id"],
        plan_code="cloud_starter", provider="sandbox", idempotency_key="append-only",
        base_url="http://127.0.0.1",
    )
    headers, body = SandboxProvider("test-sandbox-secret").callback(order, "append-paid", "paid")
    PaymentService(db, sandbox_secret="test-sandbox-secret").process_callback("sandbox", headers, body)

    with pytest.raises(sqlite3.IntegrityError):
        with db.transaction() as connection:
            connection.execute("UPDATE mt_quota_ledger SET delta=0")
    with pytest.raises(sqlite3.IntegrityError):
        with db.transaction() as connection:
            connection.execute("DELETE FROM mt_audit_log")


def test_postgresql_migration_is_explicitly_opt_in(db, monkeypatch):
    monkeypatch.delenv("MT_POSTGRES_DSN", raising=False)
    with pytest.raises(RuntimeError) as caught:
        db.migrate_postgres_from_env()
    assert "MT_POSTGRES_DSN" in str(caught.value)
