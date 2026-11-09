from __future__ import annotations

import pytest

from app.errors import ApiError
from app.multitenant.quality import QualityService
from app.multitenant.quality_boundary import assert_quality_boundary, assert_sql_has_single_budget_family

from .test_payments import paid_order


def test_quality_calibration_receipt_and_deployment_evidence(db):
    service = QualityService(db)
    baseline = service.record_baseline(
        org_id="org-quality", sample_count=30, provenance="measured",
        baseline_produced_by="IndependentVerifier", verifier_kind="IndependentModel", report_ref="report-1",
    )
    receipt = service.record_receipt(
        org_id="org-quality", baseline_receipt_id=baseline["baseline_receipt_id"],
        actor_q_bp=8000, reuse_q_bp=8250, saved_tokens=100, verification_budget=30,
        verifier_kind="IndependentModel", verifier_conf_bp=9500,
        deployment_executed=True, deployment_smoke_passed=True,
    )
    assert receipt["verdict"] == "VerifiedReuse"
    action = service.record_deployment(
        org_id="org-quality", task_id="task-1", side_effect_class="Provisioning",
        executed=True, reused=False, smoke_passed=True,
    )
    assert action["executed"] == 1

    with pytest.raises(ApiError) as caught:
        service.record_baseline(
            org_id="org-quality", sample_count=100, provenance="synthetic",
            baseline_produced_by="IndependentVerifier", verifier_kind="IndependentModel", report_ref="synthetic-report",
        )
    assert caught.value.code == "QUALITY_BASELINE_INVALID"


def test_quality_budget_has_no_cross_family_fk_or_balance_effect(db):
    _, order, _ = paid_order(db, "quality-budget@example.invalid")
    with db.connection() as connection:
        before = connection.execute("SELECT granted,consumed FROM mt_quota_balances WHERE org_id=(SELECT org_id FROM mt_orders WHERE id=?) AND unit='token'", (order["id"],)).fetchone()
    service = QualityService(db)
    service.record_quality_budget(
        org_id=order["org_id"], quality_period_key="2026-11", actor_tokens_budget=1000,
        actor_tokens_used=400, saved_tokens=100, verification_budget=30, verification_spent=20,
    )
    assert_quality_boundary()
    with pytest.raises(RuntimeError):
        assert_sql_has_single_budget_family(
            "SELECT mtq.saved_tokens + mt.delta FROM mtq_quality_budget_ledger mtq JOIN mt_quota_ledger mt ON 1=1"
        )
    with db.connection() as connection:
        after = connection.execute("SELECT granted,consumed FROM mt_quota_balances WHERE org_id=? AND unit='token'", (order["org_id"],)).fetchone()
        quality_tables = [row[0] for row in connection.execute("SELECT name FROM sqlite_master WHERE type='table' AND name LIKE 'mtq_%'")]
        for table in quality_tables:
            foreign_keys = connection.execute(f"PRAGMA foreign_key_list({table})").fetchall()
            assert not foreign_keys, f"{table} 不得持有跨族外键"
    assert tuple(before) == tuple(after)
