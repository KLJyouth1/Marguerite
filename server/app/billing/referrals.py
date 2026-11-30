"""推荐：邀请码、被邀请组织首单奖励与余额入账。"""
from __future__ import annotations

import os
import secrets

from app.errors import ApiError
from app.multitenant.audit import write_audit
from app.multitenant.util import new_id, now_ms

from . import accounts

DEFAULT_REWARD_MINOR = int(os.environ.get("BILLING_REFERRAL_REWARD_MINOR", "1000"))

# HARDCODED-CONSTANTS
# 推荐关系列表的默认页大小。
DEFAULT_LIST_LIMIT = 200


def _code(connection, org_id: str) -> str:
    row = connection.execute("SELECT code FROM mt_referral_codes WHERE org_id=?", (org_id,)).fetchone()
    if row is not None:
        return row["code"]
    for _ in range(10):
        candidate = "MG" + secrets.token_hex(4).upper()
        if connection.execute("SELECT 1 FROM mt_referral_codes WHERE code=?", (candidate,)).fetchone():
            continue
        connection.execute(
            "INSERT INTO mt_referral_codes(code,org_id,created_at_ms) VALUES(?,?,?)",
            (candidate, org_id, now_ms()),
        )
        return candidate
    raise ApiError(500, "REFERRAL_CODE_GENERATION_FAILED", "推荐码生成失败")


def code_for_org(connection, org_id: str) -> str:
    if connection.execute("SELECT 1 FROM mt_orgs WHERE id=?", (org_id,)).fetchone() is None:
        raise ApiError(404, "ORG_NOT_FOUND", "组织不存在")
    return _code(connection, org_id)


def attach(connection, *, org_id: str, code: str, at_ms: int | None = None) -> dict | None:
    at = at_ms if at_ms is not None else now_ms()
    normalized = (code or "").strip().upper()
    if not normalized:
        return None
    source = connection.execute("SELECT * FROM mt_referral_codes WHERE code=?", (normalized,)).fetchone()
    if source is None:
        raise ApiError(422, "REFERRAL_CODE_INVALID", "推荐码不存在")
    if source["org_id"] == org_id:
        raise ApiError(422, "REFERRAL_SELF_INVALID", "不能使用自己的推荐码")
    existing = connection.execute("SELECT * FROM mt_referrals WHERE invitee_org_id=?", (org_id,)).fetchone()
    if existing is not None:
        if existing["code"] != normalized:
            raise ApiError(409, "REFERRAL_ALREADY_ATTACHED", "该组织已绑定其他推荐码")
        return dict(existing)
    referral_id = new_id()
    connection.execute(
        """INSERT INTO mt_referrals
        (id,code,referrer_org_id,invitee_org_id,status,reward_minor,rewarded_at_ms,created_at_ms)
        VALUES(?,?,?,?,'pending',?,NULL,?)""",
        (referral_id, normalized, source["org_id"], org_id, DEFAULT_REWARD_MINOR, at),
    )
    write_audit(connection, org_id=org_id, actor_type="user", actor_id=org_id, action="referral.attach",
                object_type="referral", object_id=referral_id,
                after={"code": normalized, "referrer_org_id": source["org_id"]}, at_ms=at)
    return dict(connection.execute("SELECT * FROM mt_referrals WHERE id=?", (referral_id,)).fetchone())


def reward_on_first_paid(connection, *, org_id: str, actor_id: str = "system",
                         at_ms: int | None = None) -> dict | None:
    at = at_ms if at_ms is not None else now_ms()
    referral = connection.execute(
        "SELECT * FROM mt_referrals WHERE invitee_org_id=? AND status='pending'", (org_id,),
    ).fetchone()
    if referral is None:
        return None
    # 只数真实付费订单：注册试用 $0 订单（trial_id 非空、status='paid'）不计入，
    # 否则被推荐组织后续第一次真付费时 paid_count=2，推荐会被误作废、奖励永远发不出。
    paid_count = connection.execute(
        "SELECT COUNT(*) AS total FROM mt_orders WHERE org_id=? AND status IN ('paid','refunded') AND trial_id IS NULL", (org_id,),
    ).fetchone()["total"]
    if paid_count != 1:
        if paid_count > 1:
            connection.execute("UPDATE mt_referrals SET status='void' WHERE id=?", (referral["id"],))
        return None
    reward = int(referral["reward_minor"])
    if reward > 0:
        accounts.referral_reward(connection, org_id=referral["referrer_org_id"], amount_minor=reward,
                                 referral_id=referral["id"], actor_id=actor_id, at_ms=at)
    connection.execute(
        "UPDATE mt_referrals SET status='rewarded',rewarded_at_ms=? WHERE id=? AND status='pending'",
        (at, referral["id"]),
    )
    write_audit(connection, org_id=referral["referrer_org_id"], actor_type="system", actor_id=actor_id,
                action="referral.reward", object_type="referral", object_id=referral["id"],
                after={"invitee_org_id": org_id, "reward_minor": reward}, at_ms=at)
    return dict(connection.execute("SELECT * FROM mt_referrals WHERE id=?", (referral["id"],)).fetchone())


def list_referrals(connection, org_id: str | None = None, limit: int = DEFAULT_LIST_LIMIT) -> list[dict]:
    if org_id:
        rows = connection.execute(
            """SELECT * FROM mt_referrals WHERE referrer_org_id=? OR invitee_org_id=?
            ORDER BY created_at_ms DESC,id LIMIT ?""", (org_id, org_id, limit),
        ).fetchall()
    else:
        rows = connection.execute(
            "SELECT * FROM mt_referrals ORDER BY created_at_ms DESC,id LIMIT ?", (limit,),
        ).fetchall()
    return [dict(row) for row in rows]
