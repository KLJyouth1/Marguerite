from __future__ import annotations

from starlette import status

from app.errors import ApiError

from .audit import write_audit
from .quota import QuotaService
from .util import new_id, now_ms

_AUDIT_DEFAULT_LIMIT = 200


class AdminService:
    def __init__(self, db) -> None:
        self.db = db

    def update_plan(self, *, actor_id: str, code: str, price_minor: int, active: bool) -> dict:
        if price_minor < 0:
            raise ApiError(status.HTTP_422_UNPROCESSABLE_CONTENT, "PRICE_INVALID", "价格不能为负")
        with self.db.transaction() as connection:
            before = connection.execute("SELECT * FROM mt_plans WHERE code=?", (code,)).fetchone()
            if before is None:
                raise ApiError(status.HTTP_404_NOT_FOUND, "PLAN_NOT_FOUND", "计划不存在")
            connection.execute(
                "UPDATE mt_plans SET price_minor=?,active=?,updated_at_ms=? WHERE code=?",
                (price_minor, 1 if active else 0, now_ms(), code),
            )
            after = connection.execute("SELECT * FROM mt_plans WHERE code=?", (code,)).fetchone()
            write_audit(
                connection, org_id=None, actor_type="admin", actor_id=actor_id, action="price.update",
                object_type="plan", object_id=code,
                before={"price_minor": before["price_minor"], "active": before["active"]},
                after={"price_minor": after["price_minor"], "active": after["active"], "version": after["version"]},
            )
            return dict(after)

    def upsert_campaign(self, *, actor_id: str, campaign_id: str, starts_at_ms: int, ends_at_ms: int,
                        percent_off: int, priority: int, active: bool) -> dict:
        if ends_at_ms <= starts_at_ms or not 0 <= percent_off <= 100:
            raise ApiError(status.HTTP_422_UNPROCESSABLE_CONTENT, "CAMPAIGN_INVALID", "活动窗口或折扣无效")
        with self.db.transaction() as connection:
            before = connection.execute("SELECT * FROM mt_campaigns WHERE id=?", (campaign_id,)).fetchone()
            connection.execute(
                """INSERT INTO mt_campaigns
                (id,starts_at_ms,ends_at_ms,percent_off,priority,active,updated_at_ms) VALUES(?,?,?,?,?,?,?)
                ON CONFLICT(id) DO UPDATE SET starts_at_ms=excluded.starts_at_ms,
                  ends_at_ms=excluded.ends_at_ms,percent_off=excluded.percent_off,
                  priority=excluded.priority,active=excluded.active,updated_at_ms=excluded.updated_at_ms""",
                (campaign_id, starts_at_ms, ends_at_ms, percent_off, priority, 1 if active else 0, now_ms()),
            )
            after = connection.execute("SELECT * FROM mt_campaigns WHERE id=?", (campaign_id,)).fetchone()
            write_audit(
                connection, org_id=None, actor_type="admin", actor_id=actor_id, action="campaign.upsert",
                object_type="campaign", object_id=campaign_id,
                before=dict(before) if before else None, after=dict(after),
            )
            return dict(after)

    def adjust_quota(self, *, actor_id: str, org_id: str, unit: str, delta: int,
                     hard_limit: int | None, reason: str) -> dict:
        if unit not in {"token", "edg_cache"} or delta == 0 or not reason.strip():
            raise ApiError(status.HTTP_422_UNPROCESSABLE_CONTENT, "QUOTA_ADJUST_INVALID", "unit、非零 delta 与必填 reason 必须有效")
        at = now_ms()
        with self.db.transaction() as connection:
            balance = QuotaService.ensure_period(connection, org_id, unit, at)
            new_hard_limit = balance["hard_limit"] if hard_limit is None else hard_limit
            if new_hard_limit < balance["soft_limit"]:
                raise ApiError(status.HTTP_422_UNPROCESSABLE_CONTENT, "QUOTA_LIMIT_INVALID", "硬限不能低于软限")
            source_id = new_id()
            connection.execute(
                """INSERT INTO mt_quota_ledger
                (id,org_id,unit,period_start_ms,reason,source_type,source_id,
                 granted_delta,consumed_delta,delta,created_at_ms)
                VALUES(?,?,?,?, 'adjustment','admin',?,?,0,?,?)""",
                (new_id(), org_id, unit, balance["period_start_ms"], source_id, delta, delta, at),
            )
            cursor = connection.execute(
                """UPDATE mt_quota_balances SET granted=granted+?,hard_limit=?,updated_at_ms=?
                WHERE org_id=? AND unit=? AND period_start_ms=? AND granted+?>=0""",
                (delta, new_hard_limit, at, org_id, unit, balance["period_start_ms"], delta),
            )
            if cursor.rowcount != 1:
                raise ApiError(status.HTTP_409_CONFLICT, "QUOTA_ADJUST_CONFLICT", "调额会使授予量为负")
            after = connection.execute(
                "SELECT * FROM mt_quota_balances WHERE org_id=? AND unit=? AND period_start_ms=?",
                (org_id, unit, balance["period_start_ms"]),
            ).fetchone()
            write_audit(
                connection, org_id=org_id, actor_type="admin", actor_id=actor_id, action="quota.adjust",
                object_type="quota_balance", object_id=f"{org_id}:{unit}:{balance['period_start_ms']}",
                before={"granted": balance["granted"], "hard_limit": balance["hard_limit"]},
                after={"granted": after["granted"], "hard_limit": after["hard_limit"], "reason": reason,
                       "source_id": source_id},
            )
            return dict(after)

    def audit(self, limit: int = _AUDIT_DEFAULT_LIMIT) -> list[dict]:
        with self.db.connection() as connection:
            rows = connection.execute(
                """SELECT id,org_id,actor_type,actor_id,action,object_type,object_id,request_id,
                before_json,after_json,result,created_at_ms FROM mt_audit_log
                ORDER BY created_at_ms DESC,id DESC LIMIT ?""", (limit,),
            ).fetchall()
        return [dict(row) for row in rows]
