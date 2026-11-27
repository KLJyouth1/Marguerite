from __future__ import annotations

from app.errors import ApiError

from .util import json_text, new_id, now_ms

DEFAULT_QUALITY_FLOOR_BP = 8000
DEFAULT_ACTOR_Q_BP = 8000
MIN_CALIBRATION_SAMPLES = 30


class QualityService:
    """Q 质量证据与独立质量预算；不读取或修改交易配额。"""

    def __init__(self, db) -> None:
        self.db = db

    def record_baseline(self, *, org_id: str, sample_count: int, provenance: str,
                        baseline_produced_by: str, verifier_kind: str, report_ref: str,
                        quality_floor_bp: int = DEFAULT_QUALITY_FLOOR_BP, actor_q_bp: int = DEFAULT_ACTOR_Q_BP,
                        guard_version: str = "g1", tool_versions_hash: str = "t1",
                        model_version: str = "m1") -> dict:
        if (provenance != "measured" or sample_count < MIN_CALIBRATION_SAMPLES or not report_ref
                or baseline_produced_by not in {"IndependentVerifier", "OfflineRegressionJudge"}
                or verifier_kind not in {"IndependentModel", "RegressionSuite"}):
            raise ApiError(422, "QUALITY_BASELINE_INVALID", "标定必须来自独立评估者的至少 30 个实测样本")
        baseline_id = new_id()
        at = now_ms()
        with self.db.transaction() as connection:
            connection.execute(
                """INSERT INTO mtq_calibration_baselines
                (baseline_receipt_id,org_id,quality_floor_bp,actor_q_bp,sample_count,calibration_state,
                 provenance,baseline_produced_by,guard_version,tool_versions_hash,model_version,
                 verifier_kind,measured_at_ms,report_ref)
                VALUES(?,?,?,?,?,'Calibrated',?,?,?,?,?,?,?,?)""",
                (baseline_id, org_id, quality_floor_bp, actor_q_bp, sample_count, provenance,
                 baseline_produced_by, guard_version, tool_versions_hash, model_version,
                 verifier_kind, at, report_ref),
            )
            return dict(connection.execute(
                "SELECT * FROM mtq_calibration_baselines WHERE baseline_receipt_id=?", (baseline_id,),
            ).fetchone())

    def record_receipt(self, *, org_id: str, baseline_receipt_id: str, actor_q_bp: int,
                       reuse_q_bp: int, saved_tokens: int, verification_budget: int,
                       verifier_kind: str, verifier_conf_bp: int,
                       deployment_executed: bool, deployment_smoke_passed: bool) -> dict:
        with self.db.transaction() as connection:
            baseline = connection.execute(
                "SELECT * FROM mtq_calibration_baselines WHERE baseline_receipt_id=? AND org_id=?",
                (baseline_receipt_id, org_id),
            ).fetchone()
            if baseline is None or baseline["calibration_state"] != "Calibrated":
                raise ApiError(409, "QUALITY_BASELINE_INVALID", "质量回执必须绑定有效实测基线")
            delta = reuse_q_bp - actor_q_bp
            verdict = "VerifiedReuse" if (
                delta >= 0 and reuse_q_bp >= baseline["quality_floor_bp"] and saved_tokens > 0
                and verifier_kind != "DeterministicRule" and deployment_executed and deployment_smoke_passed
            ) else "RejectToActor"
            receipt_id = new_id()
            connection.execute(
                """INSERT INTO mtq_quality_receipts
                (receipt_id,org_id,node_id,guard_version,tool_versions_hash,model_version,
                 actor_q_bp,reuse_q_bp,delta_q_bp,saved_tokens,verification_budget,verifier_kind,
                 verifier_conf_bp,deployment_executed,deployment_smoke_passed,verdict,
                 quality_floor_bp,baseline_receipt_id,calibration_state,recorded_at_ms)
                VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)""",
                (receipt_id, org_id, new_id(), baseline["guard_version"], baseline["tool_versions_hash"],
                 baseline["model_version"], actor_q_bp, reuse_q_bp, delta, saved_tokens, verification_budget,
                 verifier_kind, verifier_conf_bp, int(deployment_executed), int(deployment_smoke_passed), verdict,
                 baseline["quality_floor_bp"], baseline_receipt_id, "Calibrated", now_ms()),
            )
            return dict(connection.execute(
                "SELECT * FROM mtq_quality_receipts WHERE receipt_id=?", (receipt_id,),
            ).fetchone())

    def record_deployment(self, *, org_id: str, task_id: str, side_effect_class: str,
                          executed: bool, reused: bool, smoke_passed: bool) -> dict:
        action_id = new_id()
        with self.db.transaction() as connection:
            connection.execute(
                """INSERT INTO mtq_deployment_actions
                (action_id,org_id,task_id,side_effect_class,executed,reused,smoke_passed,executed_at_ms)
                VALUES(?,?,?,?,?,?,?,?)""",
                (action_id, org_id, task_id, side_effect_class, int(executed), int(reused), int(smoke_passed), now_ms()),
            )
            return dict(connection.execute(
                "SELECT * FROM mtq_deployment_actions WHERE action_id=?", (action_id,),
            ).fetchone())

    def record_quality_budget(self, *, org_id: str, quality_period_key: str,
                              actor_tokens_budget: int, actor_tokens_used: int, saved_tokens: int,
                              verification_budget: int, verification_spent: int) -> dict:
        entry_id = new_id()
        with self.db.transaction() as connection:
            connection.execute(
                """INSERT INTO mtq_quality_budget_ledger
                (quality_budget_entry_id,org_id,quality_period_key,actor_tokens_budget,
                 actor_tokens_used,saved_tokens,verification_budget,verification_spent,recorded_at_ms)
                VALUES(?,?,?,?,?,?,?,?,?)""",
                (entry_id, org_id, quality_period_key, actor_tokens_budget, actor_tokens_used,
                 saved_tokens, verification_budget, verification_spent, now_ms()),
            )
            return dict(connection.execute(
                "SELECT * FROM mtq_quality_budget_ledger WHERE quality_budget_entry_id=?", (entry_id,),
            ).fetchone())
