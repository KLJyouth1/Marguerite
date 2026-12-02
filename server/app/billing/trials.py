"""试用：按组织发放带到期时间的配额与能力，到期或撤销时回收。"""
from __future__ import annotations

from app.errors import ApiError
from app.multitenant.audit import write_audit
from app.multitenant.quota import period_bounds
from app.multitenant.util import json_text, new_id, now_ms

from . import features, quota_ledger
from . import state as order_state

DAY_MS = 24 * 60 * 60 * 1000

# 注册试用：30 天；授予方固定写 system:register，与人工发放的试用区分开。
TRIAL_DAYS = 30
TRIAL_GRANTED_BY = "system:register"


def ensure_trial_plan(connection, at_ms: int | None = None):
    """幂等保证试用计划行存在，返回该行。

    008 迁移只在首次应用时播种；已应用过的库靠这里补齐。注册路径每次都调，
    保证注册永不因计划行缺失而失败；运营改过试用行时 ON CONFLICT DO NOTHING
    原样保留，绝不覆盖。
    """
    from .migrate import TRIAL_PLAN

    at = at_ms if at_ms is not None else now_ms()
    plan = TRIAL_PLAN
    connection.execute(
        """INSERT INTO mt_plans
        (code,version,name,price_minor,currency,token_quota,edg_quota,quota_period,
         token_soft_limit,token_hard_limit,edg_soft_limit,edg_hard_limit,
         token_overage_policy,edg_overage_policy,active,features_json,tier_id,updated_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?) ON CONFLICT(code) DO NOTHING""",
        (plan["code"], plan["version"], plan["name"], plan["price_minor"], plan["currency"],
         plan["token_quota"], plan["edg_quota"], plan["quota_period"],
         plan["token_soft_limit"], plan["token_hard_limit"],
         plan["edg_soft_limit"], plan["edg_hard_limit"],
         plan["token_overage_policy"], plan["edg_overage_policy"], plan["active"],
         plan["features_json"], plan["tier_id"], at),
    )
    row = connection.execute("SELECT * FROM mt_plans WHERE code=?", (plan["code"],)).fetchone()
    if row is None:
        raise ApiError(500, "TRIAL_PLAN_MISSING", "试用计划行缺失")
    return row


def grant_at_registration(connection, *, org_id: str, user_id: str, base_url: str = "",
                          at_ms: int | None = None) -> dict:
    """注册时授试用：与付费组织同形，缺一不可——

    mt_trials 行 + $0 试用订单 + mt_entitlements 行。只调现成的 grant 不够：
    它不建 entitlement，预检能过、结算必炸（QuotaService.ensure_period 要求
    mt_entitlements 行，否则 409 QUOTA_NOT_CONFIGURED）。

    绝不走 PaymentService.create_order：它的自助 tier 门禁会挡 0 元档，且
    _mark_paid 会触发 rewards/coupons/receipts/referrals，
    referrals.reward_on_first_paid 绝不能对 $0 试用跑（见 referrals 的
    trial_id 排除逻辑）。本函数只写订单/权益/额度/能力/审计五类行。
    """
    at = at_ms if at_ms is not None else now_ms()
    plan = ensure_trial_plan(connection, at_ms=at)
    trial_id = new_id()
    ends = at + TRIAL_DAYS * DAY_MS
    connection.execute(
        """INSERT INTO mt_trials(id,org_id,plan_code,plan_version,days,status,starts_at_ms,ends_at_ms,
        granted_by,revoked_at_ms,created_at_ms) VALUES(?,?,?,?,?,'active',?,?,?,NULL,?)""",
        (trial_id, org_id, plan["code"], plan["version"], TRIAL_DAYS, at, ends, TRIAL_GRANTED_BY, at),
    )
    order_id = new_id()
    snapshot = (base_url or "").rstrip("/")
    connection.execute(
        """INSERT INTO mt_orders
        (id,org_id,user_id,idempotency_key,plan_code,plan_version,plan_snapshot_json,
         campaign_snapshot_json,coupon_code,coupon_snapshot_json,discount_minor,balance_applied_minor,
         amount_minor,payable_minor,currency,provider,provider_order_id,status,
         callback_base_url,notify_url,payment_split_json,trial_id,created_at_ms,updated_at_ms,paid_at_ms,refunded_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,'created',?,?,?,?,?,?,NULL,NULL)""",
        (order_id, org_id, user_id, f"trial:{org_id}", plan["code"], plan["version"],
         json_text(dict(plan)), "{}", None, "[]", 0, 0, 0, 0, plan["currency"], "sandbox", None,
         snapshot, f"{snapshot}/api/v1/payments/sandbox/callback",
         json_text({"balance_minor": 0, "provider_minor": 0}), trial_id, at, at),
    )
    order = dict(connection.execute("SELECT * FROM mt_orders WHERE id=?", (order_id,)).fetchone())
    # created → pending → paid：状态机白名单不允许 created 直跳 paid。
    order = order_state.transition(connection, order, "pending", actor_type="system",
                                   actor_id=TRIAL_GRANTED_BY, reason="注册试用", at_ms=at)
    order = order_state.transition(connection, order, "paid", actor_type="system",
                                   actor_id=TRIAL_GRANTED_BY, reason="注册试用 $0", at_ms=at)
    connection.execute("UPDATE mt_orders SET paid_at_ms=? WHERE id=?", (at, order_id))
    entitlement_id = new_id()
    connection.execute(
        """INSERT INTO mt_entitlements
        (id,org_id,plan_code,plan_version,source_order_id,status,starts_at_ms,ends_at_ms,revoked_at_ms,created_at_ms)
        VALUES(?,?,?,?,?,'active',?,?,NULL,?) ON CONFLICT(source_order_id) DO NOTHING""",
        (entitlement_id, org_id, plan["code"], plan["version"], order_id, at, ends, at),
    )
    entitlement = connection.execute(
        "SELECT * FROM mt_entitlements WHERE source_order_id=?", (order_id,),
    ).fetchone()
    if entitlement is None or entitlement["plan_version"] != plan["version"] or entitlement["org_id"] != org_id:
        raise ApiError(409, "ENTITLEMENT_CONFLICT", "试用订单来源权益不一致")
    # 与 _mark_paid 同款：source_type='period' + source_id='{order_id}:{period_start}'。
    # QuotaService.ensure_period 用同一 source_id 授额，账本唯一键
    # (org_id,unit,period_start_ms,reason,source_type,source_id) 命中后
    # ON CONFLICT DO NOTHING，立即授额与结算授额绝不双倍。
    grant_start, _ = period_bounds(plan["quota_period"], at)
    grants = quota_ledger.grant_plan(
        connection, org_id=org_id, plan=plan, source_type="period",
        source_id=f"{order_id}:{grant_start}", at_ms=at,
    )
    feature_keys = features.grant_plan_features(
        connection, org_id=org_id, plan=plan, source_type="trial", source_id=trial_id,
        granted_by=TRIAL_GRANTED_BY, ends_at_ms=ends, at_ms=at,
    )
    write_audit(connection, org_id=org_id, actor_type="system", actor_id=TRIAL_GRANTED_BY,
                action="trial.grant", object_type="trial", object_id=trial_id,
                after={"plan_code": plan["code"], "days": TRIAL_DAYS, "ends_at_ms": ends,
                       "quota": grants, "features": feature_keys, "reason": "register"}, at_ms=at)
    write_audit(connection, org_id=org_id, actor_type="system", actor_id=TRIAL_GRANTED_BY,
                action="entitlement.grant", object_type="entitlement", object_id=entitlement["id"],
                after={"source_order_id": order_id, "plan_version": plan["version"]}, at_ms=at)
    return {
        "trial": dict(connection.execute("SELECT * FROM mt_trials WHERE id=?", (trial_id,)).fetchone()),
        "order": dict(connection.execute("SELECT * FROM mt_orders WHERE id=?", (order_id,)).fetchone()),
        "entitlement": dict(entitlement),
        "quota_grants": grants,
        "feature_keys": feature_keys,
    }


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
