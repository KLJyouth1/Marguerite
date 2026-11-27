"""试用：按组织发放带到期时间的配额与能力，到期或撤销时回收。"""
from __future__ import annotations

from app.errors import ApiError
from app.multitenant.audit import write_audit
from app.multitenant.quota import period_bounds
from app.multitenant.util import new_id, now_ms

from . import features, quota_ledger

DAY_MS = 24 * 60 * 60 * 1000


def _trial(connection, trial_id: str):
    row = connection.execute("SELECT * FROM mt_trials WHERE id=?", (trial_id,)).fetchone()
    if row is None:
        raise ApiError(404, "TRIAL_NOT_FOUND", "试用不存在")
    return row


def _active_trial(connection, org_id: str, at: int):
    return connection.execute(
        "SELECT * FROM mt_trials WHERE org_id=? AND status='active' AND ends_at_ms>?", (org_id, at),
    ).fetchone()


def grant(connection, *, org_id: str, plan_code: str, days: int, granted_by: str,
          actor_type: str = "admin", actor_id: str | None = None, reason: str = "",
          at_ms: int | None = None) -> dict:
    at = at_ms if at_ms is not None else now_ms()
    if days <= 0 or days > 365:
        raise ApiError(422, "TRIAL_DAYS_INVALID", "试用天数需在 1–365 之间")
    if connection.execute("SELECT 1 FROM mt_orgs WHERE id=?", (org_id,)).fetchone() is None:
        raise ApiError(404, "ORG_NOT_FOUND", "组织不存在")
    plan = connection.execute("SELECT * FROM mt_plans WHERE code=?", (plan_code,)).fetchone()
    if plan is None:
        raise ApiError(404, "PLAN_NOT_FOUND", "试用所用计划不存在")
    if _active_trial(connection, org_id, at) is not None:
        raise ApiError(409, "TRIAL_ALREADY_ACTIVE", "该组织已有进行中的试用")
    trial_id = new_id()
    ends = at + days * DAY_MS
    connection.execute(
        """INSERT INTO mt_trials(id,org_id,plan_code,plan_version,days,status,starts_at_ms,ends_at_ms,
        granted_by,revoked_at_ms,created_at_ms) VALUES(?,?,?,?,?,'active',?,?,?,NULL,?)""",
        (trial_id, org_id, plan_code, plan["version"], days, at, ends, granted_by, at),
    )
    grants = quota_ledger.grant_plan(connection, org_id=org_id, plan=plan, source_type="trial",
                                     source_id=trial_id, at_ms=at)
    feature_keys = features.grant_plan_features(
        connection, org_id=org_id, plan=plan, source_type="trial", source_id=trial_id,
        granted_by=granted_by, ends_at_ms=ends, at_ms=at,
    )
    write_audit(connection, org_id=org_id, actor_type=actor_type, actor_id=actor_id or granted_by,
                action="trial.grant", object_type="trial", object_id=trial_id,
                after={"plan_code": plan_code, "days": days, "ends_at_ms": ends,
                       "quota": grants, "features": feature_keys, "reason": reason}, at_ms=at)
    return {
        "trial": dict(connection.execute("SELECT * FROM mt_trials WHERE id=?", (trial_id,)).fetchone()),
        "quota_grants": grants, "feature_keys": feature_keys,
    }


def _revoke_quota(connection, trial, at: int, actor_id: str) -> dict[str, int]:
    plan = connection.execute(
        "SELECT * FROM mt_plans WHERE code=? AND version=?", (trial["plan_code"], trial["plan_version"]),
    ).fetchone()
    if plan is None:
        return {}
    result: dict[str, int] = {}
    for unit, prefix in (("token", "token"), ("edg_cache", "edg")):
        amount = int(plan[f"{prefix}_quota"])
        if amount <= 0:
            continue
        start, _ = period_bounds(plan["quota_period"], trial["starts_at_ms"])
        balance = connection.execute(
            "SELECT * FROM mt_quota_balances WHERE org_id=? AND unit=? AND period_start_ms=?",
            (trial["org_id"], unit, start),
        ).fetchone()
        if balance is None:
            continue
        # 只回收「未使用」的额度：已消耗部分无法追回，若按 granted 全量扣减，
        # granted 会小于 consumed，余额变负并吞掉下一次购买的额度。
        unused = max(int(balance["granted"]) - int(balance["consumed"]), 0)
        revoke = min(amount, unused)
        if revoke <= 0:
            result[unit] = 0
            continue
        cursor = connection.execute(
            """INSERT INTO mt_quota_ledger
            (id,org_id,unit,period_start_ms,reason,source_type,source_id,
             granted_delta,consumed_delta,delta,created_at_ms)
            VALUES(?,?,?,?, 'refund','admin',?,?,0,?,?) ON CONFLICT DO NOTHING""",
            (new_id(), trial["org_id"], unit, start, f"{trial['id']}:expire", -revoke, -revoke, at),
        )
        if cursor.rowcount == 1:
            connection.execute(
                """UPDATE mt_quota_balances SET granted=granted-?,updated_at_ms=?
                WHERE org_id=? AND unit=? AND period_start_ms=? AND granted>=?""",
                (revoke, at, trial["org_id"], unit, start, revoke),
            )
        result[unit] = revoke
    return result


def _close(connection, trial, status: str, *, actor_type: str, actor_id: str, reason: str, at: int) -> dict:
    if trial["status"] != "active":
        return {"trial_id": trial["id"], "status": trial["status"], "already_closed": True}
    revoked_quota = _revoke_quota(connection, trial, at, actor_id)
    features.revoke_source(connection, source_type="trial", source_id=trial["id"],
                           actor_id=actor_id, reason=f"trial-{status}", at_ms=at)
    connection.execute(
        "UPDATE mt_trials SET status=?,revoked_at_ms=? WHERE id=? AND status='active'",
        (status, at, trial["id"]),
    )
    row = connection.execute("SELECT * FROM mt_trials WHERE id=?", (trial["id"],)).fetchone()
    write_audit(connection, org_id=trial["org_id"], actor_type=actor_type, actor_id=actor_id,
                action=f"trial.{status}", object_type="trial", object_id=trial["id"],
                before={"status": "active"}, after={"status": row["status"], "quota_revoked": revoked_quota,
                                                     "reason": reason}, at_ms=at)
    return {"trial": dict(row), "quota_revoked": revoked_quota, "already_closed": False}


def revoke(connection, trial_id: str, *, actor_type: str, actor_id: str, reason: str,
           at_ms: int | None = None) -> dict:
    at = at_ms if at_ms is not None else now_ms()
    return _close(connection, _trial(connection, trial_id), "revoked",
                  actor_type=actor_type, actor_id=actor_id, reason=reason, at=at)


def expire_due(connection, at_ms: int | None = None) -> list[dict]:
    at = at_ms if at_ms is not None else now_ms()
    rows = connection.execute(
        "SELECT * FROM mt_trials WHERE status='active' AND ends_at_ms<=?", (at,),
    ).fetchall()
    return [
        _close(connection, row, "expired", actor_type="system", actor_id="scheduler",
               reason="trial-expired", at=at)
        for row in rows
    ]


def list_for_org(connection, org_id: str) -> list[dict]:
    rows = connection.execute(
        "SELECT * FROM mt_trials WHERE org_id=? ORDER BY created_at_ms DESC,id", (org_id,),
    ).fetchall()
    return [dict(row) for row in rows]
