"""官网管理台商业接口：用户/组织、余额、订单、优惠、试用、权益与对账。

所有写操作在返回前回读数据库；回读不一致直接报错，不返回 ok。
"""
from __future__ import annotations

import hashlib
import json
import os
import uuid
from typing import Literal

from fastapi import APIRouter, Depends, Query, Request, Response
from pydantic import BaseModel, ConfigDict, Field

from app import desktop_license
from app.admin_lists import ORDER_STATUSES, Paging, check_status
from app.auth import require_roles
from app.errors import ApiError
from app.multitenant.audit import write_audit
from app.multitenant.auth import normalize_display_name, public_user, validate_avatar
from app.multitenant.db import Database
from app.multitenant.payments import PaymentService, SandboxProvider
from app.multitenant.quota import QuotaService
from app.multitenant.util import new_id, now_ms

from . import accounts, coupons, features, referrals, receipts, tier_gate, trials
from . import state as order_state
from app import rewards

router = APIRouter(prefix="/api/admin/billing", tags=["billing-admin"])
WRITE_ROLES = ("owner", "operator")
SANDBOX_WARNING = "沙箱渠道：仅本地演示与对账，不产生真实扣款"
RESET_CARD_PERIODS = ("day", "week", "month", "quarter", "year", "rolling", "once", "none")
QUOTA_PERIODS = ("day", "week", "month")
DEVICE_LIMIT_POLICIES = ("reject", "evict_oldest")

# HARDCODED-CONSTANTS
# 运营接口的校验边界与缺省：全部集中在此，避免散落成裸数字。
NON_NEGATIVE = 0  # ge=0：允许 0，表示「未启用 / 不限」
POSITIVE = 1  # ge=1：至少 1（计数、间隔、天数）
SQL_TRUE = 1  # SQLite 整型布尔
SQL_FALSE = 0
DEFAULT_PER_USER_LIMIT = 1
PER_USER_LIMIT_MAX = 1_000
STACK_GROUP_MAX_CHARS = 40
TOKEN_QUOTA_MAX = 1_000_000_000_000
MONTHLY_STARS_MAX = 100_000_000
RESET_CARDS_MAX = 100
DEVICES_MAX = 100
MAX_CONCURRENCY = 4096
KEY_LIMIT_MAX = 10_000
MODEL_IDS_MAX = 100
INTERVAL_MAX_DAYS = 365
REASON_MAX_CHARS = 300
EXPIRES_MAX_DAYS = 3_650
DEFAULT_LIMIT_ORGS = 500
LIMIT_ORGS_MAX = 5_000
IDEMPOTENCY_MAX_CHARS = 200
NOTE_MAX_CHARS = 500
BONUS_PER_USER_MAX = 100_000
BUSY_TIMEOUT_MS = 30_000
DEFAULT_PAGE_LIMIT = 50
PAGE_LIMIT_MAX = 200
DEFAULT_REDEMPTIONS_LIMIT = 100
REDEMPTIONS_LIMIT_MAX = 500
DEFAULT_DEVICE_LIMIT = 1
DEFAULT_RESET_INTERVAL = 1
ATTEMPT_STEP = 1
SOFT_LIMIT_RATIO = 0.8


class TopupInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    amount_minor: int = Field(gt=0, le=100_000_000)
    idempotency_key: str = Field(default="", max_length=IDEMPOTENCY_MAX_CHARS)
    memo: str = Field(default="", max_length=500)


class AdjustInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    delta_minor: int
    reason: str = Field(min_length=1, max_length=500)
    reason_code: str = Field(default="manual_adjustment", pattern="^[a-z_]{3,60}$")


class AdminOrderInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    org_id: str = Field(min_length=1, max_length=100)
    plan_code: str = Field(min_length=1, max_length=100)
    coupon_codes: list[str] = Field(default_factory=list, max_length=3)
    use_balance: bool = False


class CouponInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    code: str = Field(min_length=2, max_length=40)
    name: str = Field(min_length=1, max_length=120)
    kind: str = Field(pattern="^(percent|amount)$")
    value: int = Field(gt=0)
    min_amount_minor: int = Field(default=0, ge=0)
    max_discount_minor: int | None = Field(default=None, ge=1)
    valid_from_ms: int
    valid_to_ms: int
    total_limit: int | None = Field(default=None, ge=POSITIVE)
    per_user_limit: int = Field(default=DEFAULT_PER_USER_LIMIT, ge=POSITIVE, le=PER_USER_LIMIT_MAX)
    stack_group: str = Field(default="default", max_length=STACK_GROUP_MAX_CHARS)
    stackable: bool = False
    active: bool = True


class TrialInput(BaseModel):
    org_id: str = Field(min_length=1, max_length=100)
    plan_code: str = Field(default="cloud_starter", min_length=1, max_length=100)
    days: int = Field(default=14, ge=1, le=3_650)


class UserGiftInput(BaseModel):
    """按用户赠送：多组织账户必须显式给 org_id，防止把权益送错组织。"""

    model_config = ConfigDict(str_strip_whitespace=True)
    user_id: str = Field(default="", max_length=100)
    email: str = Field(default="", max_length=320)
    org_id: str = Field(default="", max_length=100)
    plan_code: str = Field(default="cloud_starter", min_length=1, max_length=100)
    days: int = Field(default=30, ge=1, le=3_650)
    feature_keys: list[str] = Field(default_factory=list, max_length=50)
    reason: str = Field(default="管理员赠送会员", min_length=1, max_length=300)


class RegistrationGiftInput(BaseModel):
    """新账号注册赠礼：全局配置，不按组织隔离。"""

    model_config = ConfigDict(str_strip_whitespace=True)
    enabled: bool = True
    plan_code: str = Field(default="trial", min_length=1, max_length=100)
    days: int = Field(default=30, ge=1, le=3_650)
    feature_keys: list[str] = Field(default_factory=list, max_length=50)
    reason: str = Field(default="后台调整注册赠礼", min_length=1, max_length=300)


class FeatureGrantInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    subject_type: str = Field(pattern="^(org|user)$")
    subject_id: str = Field(min_length=1, max_length=100)
    feature_key: str = Field(min_length=1, max_length=120)
    enabled: bool = True
    ends_at_ms: int | None = None
    reason: str = Field(default="", max_length=500)


class FeatureRevokeInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    subject_type: str = Field(pattern="^(org|user)$")
    subject_id: str = Field(min_length=1, max_length=100)
    feature_key: str = Field(min_length=1, max_length=120)
    reason: str = Field(default="", max_length=500)


class PlanAdminInput(BaseModel):
    price_minor: int = Field(ge=0)
    active: bool = True
    name: str | None = Field(default=None, min_length=1, max_length=120)
    features: list[str] | None = None
    # 档位边界（写 license_tiers）；与计划额度一起在同一个后台表单里维护。
    rpm: int | None = Field(default=None, ge=NON_NEGATIVE, le=1_000_000)
    concurrency: int | None = Field(default=None, ge=NON_NEGATIVE, le=MAX_CONCURRENCY)
    key_limit: int | None = Field(default=None, ge=-POSITIVE, le=KEY_LIMIT_MAX)
    model_ids: list[str] | None = Field(default=None, max_length=MODEL_IDS_MAX)
    # 含额度（原始 token 个数）；改这里会同步重算 soft/hard，避免与套餐额度脱节。
    token_quota: int | None = Field(default=None, ge=NON_NEGATIVE, le=TOKEN_QUOTA_MAX)
    monthly_stars: int | None = Field(default=None, ge=NON_NEGATIVE, le=MONTHLY_STARS_MAX)
    monthly_reset_cards: int | None = Field(default=None, ge=NON_NEGATIVE, le=RESET_CARDS_MAX)
    # 2026-11-14 档位权益：设备上限、超限处置、重置卡周期与额度重置周期都由后台按档位配置。
    max_devices: int | None = Field(default=None, ge=POSITIVE, le=DEVICES_MAX)
    device_limit_policy: Literal["reject", "evict_oldest"] | None = None
    reset_card_period: Literal[
        "day", "week", "month", "quarter", "year", "rolling", "once", "none"
    ] | None = None
    # 自然周期=每 N 个周期发一次；rolling=每 N 天一个滑动窗口。
    reset_card_interval: int | None = Field(default=None, ge=POSITIVE, le=INTERVAL_MAX_DAYS)
    quota_period: Literal["day", "week", "month"] | None = None


class ResetCardBulkInput(BaseModel):
    """按用户群体一键发卡：筛选与发放同一条事务，dry_run 只回预览。"""

    model_config = ConfigDict(str_strip_whitespace=True)
    plan_codes: list[str] = Field(default_factory=list, max_length=50)
    org_status: Literal["active", "suspended", "any"] = "active"
    org_ids: list[str] = Field(default_factory=list, max_length=500)
    created_after_ms: int | None = None
    created_before_ms: int | None = None
    member_count_min: int | None = Field(default=None, ge=0, le=1_000_000)
    member_count_max: int | None = Field(default=None, ge=0, le=1_000_000)
    count: int = Field(default=1, ge=1, le=100)
    reason: str = Field(default="", max_length=REASON_MAX_CHARS)
    expires_in_days: int | None = Field(default=None, ge=POSITIVE, le=EXPIRES_MAX_DAYS)
    dry_run: bool = True
    limit_orgs: int = Field(default=DEFAULT_LIMIT_ORGS, ge=POSITIVE, le=LIMIT_ORGS_MAX)
    # 幂等键：同一次运营动作重复提交（网络重试/双击）只产生一个批次。
    idempotency_key: str = Field(default="", max_length=IDEMPOTENCY_MAX_CHARS)


class RechargeBonusInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    name: str = Field(min_length=1, max_length=120)
    min_amount_minor: int = Field(ge=1, le=100_000_000)
    bonus_stars: int = Field(default=0, ge=0, le=100_000_000)
    bonus_cards: int = Field(default=0, ge=0, le=100)
    starts_at_ms: int
    ends_at_ms: int
    active: bool = True
    priority: int = Field(default=0, ge=-1000, le=1000)
    note: str = Field(default="", max_length=NOTE_MAX_CHARS)
    # 2026-11-14：是否与其他「可叠加」规则同时生效；0 = 单用户不限次数。
    stackable: bool = False
    per_user_limit: int = Field(default=NON_NEGATIVE, ge=NON_NEGATIVE, le=BONUS_PER_USER_MAX)


class QuotaAdjustInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    unit: Literal["token", "edg_cache"]
    delta: int
    reason: str = Field(min_length=1, max_length=500)
    idempotency_key: str = Field(default="", max_length=IDEMPOTENCY_MAX_CHARS)


class RpmInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    rpm: int = Field(ge=0, le=1_000_000)
    key_id: str = Field(default="", max_length=100)
    user_id: str = Field(default="", max_length=100)


class LoginUnlockInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    email: str = Field(min_length=3, max_length=320)
    # 限流键是 sha256(salt:email:client_ip)，必须提供登录时的来源 IP 才能定位记录。
    client_ip: str = Field(min_length=1, max_length=64)


class OwnerTransferInput(BaseModel):
    user_id: str = Field(min_length=1, max_length=100)


class PartialRefundInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    amount_minor: int = Field(gt=0, le=100_000_000)
    reason: str = Field(default="", max_length=500)
    idempotency_key: str = Field(default="", max_length=IDEMPOTENCY_MAX_CHARS)


def database(request: Request) -> Database:
    return Database(request.app.state.settings.database_url, busy_timeout_ms=BUSY_TIMEOUT_MS)


def payment_service(request: Request) -> PaymentService:
    return PaymentService(
        database(request), sandbox_secret=os.environ.get("SANDBOX_PAYMENT_SECRET", ""),
    )


def _check(condition: bool, code: str, message: str) -> None:
    if not condition:
        raise ApiError(500, "READBACK_MISMATCH", message)


def _order(connection, order_id: str):
    row = connection.execute("SELECT * FROM mt_orders WHERE id=?", (order_id,)).fetchone()
    if row is None:
        raise ApiError(404, "ORDER_NOT_FOUND", "订单不存在")
    return row


def _order_owner(connection, org_id: str) -> str:
    row = connection.execute(
        "SELECT user_id FROM mt_memberships WHERE org_id=? AND role='owner' ORDER BY created_at_ms LIMIT 1",
        (org_id,),
    ).fetchone()
    if row is None:
        raise ApiError(404, "ORG_OWNER_NOT_FOUND", "组织没有 owner")
    return row["user_id"]


GATEWAY_KEY_COLUMNS = "id,org_id,user_id,name,prefix,rpm,revoked_at_ms,created_at_ms,last_used_at_ms"


def _gateway_keys_ready(connection, dialect: str) -> bool:
    """gw_api_keys 归网关线；这里只读列值与改 rpm，不建表、不改结构。"""
    try:
        if dialect == "postgres":
            row = connection.execute("SELECT to_regclass('public.gw_api_keys') AS name").fetchone()
            return bool(row and row["name"])
        row = connection.execute(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name='gw_api_keys'"
        ).fetchone()
        return row is not None
    except Exception:
        return False


def _gateway_keys(connection, org_id: str) -> list[dict]:
    return [dict(row) for row in connection.execute(
        f"SELECT {GATEWAY_KEY_COLUMNS} FROM gw_api_keys WHERE org_id=? ORDER BY created_at_ms DESC",
        (org_id,),
    ).fetchall()]


def _current_quota_rows(connection, org_id: str, at_ms: int) -> list[dict]:
    return [dict(row) for row in connection.execute(
        """SELECT unit,period_start_ms,period_end_ms,granted,consumed,soft_limit,hard_limit,overage_policy
        FROM mt_quota_balances WHERE org_id=? AND period_start_ms<=? AND period_end_ms>?
        ORDER BY unit""",
        (org_id, at_ms, at_ms),
    ).fetchall()]


@router.get("/overview")
def overview(request: Request, _: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).connection() as connection:
        counts = {
            "orgs": connection.execute("SELECT COUNT(*) AS n FROM mt_orgs").fetchone()["n"],
            "users": connection.execute("SELECT COUNT(*) AS n FROM mt_users").fetchone()["n"],
            "orders": connection.execute("SELECT COUNT(*) AS n FROM mt_orders").fetchone()["n"],
            "paid_orders": connection.execute("SELECT COUNT(*) AS n FROM mt_orders WHERE status='paid'").fetchone()["n"],
            "active_entitlements": connection.execute(
                "SELECT COUNT(*) AS n FROM mt_entitlements WHERE status='active'").fetchone()["n"],
            "active_trials": connection.execute(
                "SELECT COUNT(*) AS n FROM mt_trials WHERE status='active'").fetchone()["n"],
            "coupons": connection.execute("SELECT COUNT(*) AS n FROM mt_coupons WHERE active=1").fetchone()["n"],
        }
        status_rows = connection.execute(
            "SELECT status,COUNT(*) AS n FROM mt_orders GROUP BY status ORDER BY status"
        ).fetchall()
        money = {
            "gross_paid_minor": connection.execute(
                "SELECT COALESCE(SUM(amount_minor),0) AS n FROM mt_orders WHERE status IN ('paid','refunded')"
            ).fetchone()["n"],
            "refunded_minor": connection.execute(
                "SELECT COALESCE(SUM(refunded_amount_minor),0) AS n FROM mt_orders").fetchone()["n"],
            "balance_liability_minor": connection.execute(
                "SELECT COALESCE(SUM(balance_minor),0) AS n FROM mt_accounts WHERE owner_type='org'").fetchone()["n"],
        }
        recent = [dict(row) for row in connection.execute(
            "SELECT id,org_id,plan_code,amount_minor,payable_minor,status,provider,created_at_ms "
            "FROM mt_orders ORDER BY created_at_ms DESC,id LIMIT 8").fetchall()]
        reconcile = accounts.reconcile(connection)
        coupon_issues = coupons.reconcile(connection)
    return {
        "counts": counts, "order_status": [dict(row) for row in status_rows], "money": money,
        "recent_orders": recent,
        "reconcile": {"ok": reconcile["ok"] and not coupon_issues,
                      "issues": reconcile["issues"] + [{"type": "coupon_count", **item} for item in coupon_issues]},
        "channel": {"mode": "sandbox", "warning": SANDBOX_WARNING},
        "multitenant_enabled": bool(request.app.state.settings.multitenant_enabled),
    }


@router.get("/orgs")
def list_orgs(request: Request, response: Response, q: str = "", paging: Paging = Depends(),
              _: dict = Depends(require_roles(*WRITE_ROLES))):
    like = f"%{q.strip()}%"
    args = (q.strip(), like, like, like)
    where = """(?='' OR o.id LIKE ? OR o.name LIKE ? OR EXISTS(
                SELECT 1 FROM mt_memberships m3 JOIN mt_users u3 ON u3.id=m3.user_id
                WHERE m3.org_id=o.id AND u3.email LIKE ?))"""
    with database(request).connection() as connection:
        total = int(connection.execute(f"SELECT COUNT(*) AS n FROM mt_orgs o WHERE {where}", args).fetchone()["n"])
        paging.headers(response, total)
        rows = connection.execute(
            f"""SELECT o.id,o.name,o.status,o.created_at_ms,
            (SELECT u.email FROM mt_memberships m JOIN mt_users u ON u.id=m.user_id
             WHERE m.org_id=o.id AND m.role='owner' ORDER BY m.created_at_ms LIMIT 1) AS owner_email,
            COALESCE((SELECT a.balance_minor FROM mt_accounts a WHERE a.org_id=o.id AND a.owner_type='org' LIMIT 1),0) AS balance_minor,
            (SELECT COUNT(*) FROM mt_orders x WHERE x.org_id=o.id) AS order_count,
            (SELECT COUNT(*) FROM mt_memberships m2 WHERE m2.org_id=o.id) AS member_count
            FROM mt_orgs o
            WHERE {where}
            ORDER BY o.created_at_ms DESC,o.id LIMIT ? OFFSET ?""",
            (*args, paging.limit, paging.offset),
        ).fetchall()
    return [dict(row) for row in rows]


@router.get("/orgs/{org_id}")
def org_detail(org_id: str, request: Request, _: dict = Depends(require_roles(*WRITE_ROLES))):
    db = database(request)
    at = now_ms()
    with db.connection() as connection:
        org = connection.execute("SELECT * FROM mt_orgs WHERE id=?", (org_id,)).fetchone()
        if org is None:
            raise ApiError(404, "ORG_NOT_FOUND", "组织不存在")
        members = [dict(row) for row in connection.execute(
            """SELECT m.user_id,u.email,u.display_name,u.avatar,m.role,m.created_at_ms
            FROM mt_memberships m JOIN mt_users u ON u.id=m.user_id
            WHERE m.org_id=? ORDER BY m.created_at_ms""", (org_id,),
        ).fetchall()]
        entitlements = [dict(row) for row in connection.execute(
            "SELECT * FROM mt_entitlements WHERE org_id=? ORDER BY created_at_ms DESC,id", (org_id,)).fetchall()]
        orders = [dict(row) for row in connection.execute(
            "SELECT id,plan_code,amount_minor,payable_minor,status,provider,created_at_ms FROM mt_orders "
            "WHERE org_id=? ORDER BY created_at_ms DESC,id LIMIT 50", (org_id,)).fetchall()]
        trial_rows = trials.list_for_org(connection, org_id)
        owner_id = next((item["user_id"] for item in members if item["role"] == "owner"), None)
        effective = features.effective(connection, org_id=org_id, user_id=owner_id)
        balance = accounts.balance_of(connection, org_id)
        entries = accounts.ledger(connection, org_id, 50)
        quota_rows = _current_quota_rows(connection, org_id, at)
        gateway_ready = _gateway_keys_ready(connection, db.dialect)
        keys = _gateway_keys(connection, org_id) if gateway_ready else []
        tier = tier_gate.resolve_org_tier(connection, org_id)
    return {
        "org": dict(org), "members": members, "balance": balance, "entitlements": entitlements,
        "orders": orders, "trials": trial_rows, "features": effective, "ledger": entries,
        "quota": quota_rows, "keys": keys, "gateway_ready": gateway_ready, "tier": tier,
    }


class UserProfileInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    display_name: str | None = Field(default=None, max_length=40)
    avatar: str | None = Field(default=None, max_length=300_000)


@router.get("/users")
def admin_users(request: Request, q: str = "", limit: int = Query(default=DEFAULT_PAGE_LIMIT, ge=POSITIVE, le=PAGE_LIMIT_MAX),
                _: dict = Depends(require_roles(*WRITE_ROLES))):
    """账号资料检索：邮箱/展示名模糊匹配，只返回官网需要的公开字段。"""
    keyword = f"%{q.strip()}%" if q.strip() else "%"
    with database(request).connection() as connection:
        rows = connection.execute(
            """SELECT u.id,u.email,u.display_name,u.avatar,u.status,u.created_at_ms,
            (SELECT COUNT(*) FROM mt_memberships m WHERE m.user_id=u.id) AS org_count
            FROM mt_users u
            WHERE u.email LIKE ? OR u.display_name LIKE ?
            ORDER BY u.created_at_ms DESC,u.id LIMIT ?""",
            (keyword, keyword, limit),
        ).fetchall()
    return [dict(row) for row in rows]


@router.put("/users/{user_id}/profile")
def admin_update_user_profile(user_id: str, payload: UserProfileInput, request: Request,
                              identity: dict = Depends(require_roles(*WRITE_ROLES))):
    """后台修改展示名/头像；与用户自改共用同一套校验与回读。"""
    if payload.display_name is None and payload.avatar is None:
        raise ApiError(422, "PROFILE_EMPTY", "至少提供一个需要修改的资料字段")
    name = None if payload.display_name is None else normalize_display_name(payload.display_name)
    avatar = None if payload.avatar is None else validate_avatar(payload.avatar)
    with database(request).transaction() as connection:
        before = connection.execute("SELECT * FROM mt_users WHERE id=?", (user_id,)).fetchone()
        if before is None:
            raise ApiError(404, "USER_NOT_FOUND", "用户不存在")
        connection.execute(
            "UPDATE mt_users SET display_name=?,avatar=?,updated_at_ms=? WHERE id=?",
            (before["display_name"] if name is None else name,
             before["avatar"] if avatar is None else avatar, now_ms(), user_id),
        )
        after = connection.execute("SELECT * FROM mt_users WHERE id=?", (user_id,)).fetchone()
        if name is not None and after["display_name"] != name:
            raise ApiError(500, "USER_PROFILE_READBACK", "展示名更新后回读不一致")
        if avatar is not None and after["avatar"] != avatar:
            raise ApiError(500, "USER_PROFILE_READBACK", "头像更新后回读不一致")
        write_audit(
            connection, org_id=None, actor_type="admin", actor_id=identity["admin_user_id"],
            action="user.profile.update", object_type="user", object_id=user_id,
            before={"display_name": before["display_name"], "avatar": before["avatar"]},
            after={"display_name": after["display_name"], "avatar": after["avatar"]},
        )
    return {"user": public_user(after)}


@router.get("/orgs/{org_id}/tier")
def org_tier(org_id: str, request: Request, _: dict = Depends(require_roles(*WRITE_ROLES))):
    """返回组织当前档位与四条边界的实际取值（供管理台与验收回读）。"""
    with database(request).connection() as connection:
        return tier_gate.resolve_org_tier(connection, org_id)


@router.get("/orgs/{org_id}/devices")
def org_devices(org_id: str, request: Request, _: dict = Depends(require_roles(*WRITE_ROLES))):
    """后台查看组织已绑定桌面设备；上限与超限策略来自档位实时配置。"""
    with database(request).connection() as connection:
        tier = tier_gate.resolve_org_tier(connection, org_id)
        rows = connection.execute(
            """SELECT id,user_id,device_name,created_at_ms,last_seen_at_ms,revoked_at_ms
            FROM desktop_devices WHERE org_id=? ORDER BY created_at_ms DESC,id DESC LIMIT 500""",
            (org_id,),
        ).fetchall()
    devices = [dict(row) for row in rows]
    return {
        "org_id": org_id,
        "limit": int(tier.get("plan", {}).get("max_devices", DEFAULT_DEVICE_LIMIT) or NON_NEGATIVE),
        "policy": tier.get("plan", {}).get("device_limit_policy", "reject"),
        "bound": sum(1 for row in devices if row["revoked_at_ms"] is None),
        "devices": devices,
    }


@router.post("/orgs/{org_id}/devices/{device_id}/revoke")
def revoke_org_device(org_id: str, device_id: str, request: Request,
                      identity: dict = Depends(require_roles(*WRITE_ROLES))):
    return desktop_license.admin_revoke_device(
        database(request), org_id=org_id, device_id=device_id, actor_id=identity["admin_user_id"],
    )


@router.get("/orgs/{org_id}/ledger")
def org_ledger(org_id: str, request: Request, response: Response, paging: Paging = Depends(),
               _: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).connection() as connection:
        paging.headers(response, accounts.ledger_count(connection, org_id))
        return accounts.ledger(connection, org_id, paging.limit, paging.offset)


@router.post("/orgs/{org_id}/quota/adjust")
def quota_adjust(org_id: str, payload: QuotaAdjustInput, request: Request,
                 identity: dict = Depends(require_roles(*WRITE_ROLES))):
    """调整当前周期额度；写 adjustment 分录、审计，并在返回前回读校验。"""
    if payload.delta == 0:
        raise ApiError(422, "QUOTA_DELTA_ZERO", "调整量不能为 0")
    db = database(request)
    at = now_ms()
    actor = identity["admin_user_id"]
    source_id = payload.idempotency_key or f"admin-quota-{uuid.uuid4().hex}"
    with db.transaction() as connection:
        row = connection.execute(
            """SELECT * FROM mt_quota_balances
            WHERE org_id=? AND unit=? AND period_start_ms<=? AND period_end_ms>?
            ORDER BY period_start_ms DESC LIMIT 1""",
            (org_id, payload.unit, at, at),
        ).fetchone()
        if row is None:
            raise ApiError(409, "QUOTA_PERIOD_MISSING", "组织当前周期没有额度记录，无法调整")
        before = dict(row)
        desired = int(row["granted"]) + payload.delta
        cursor = connection.execute(
            """INSERT INTO mt_quota_ledger
            (id,org_id,unit,period_start_ms,reason,source_type,source_id,
             granted_delta,consumed_delta,delta,created_at_ms)
            VALUES(?,?,?,?, 'adjustment','admin',?,?,0,?,?) ON CONFLICT DO NOTHING""",
            (new_id(), org_id, payload.unit, row["period_start_ms"], source_id,
             payload.delta, payload.delta, at),
        )
        duplicate = cursor.rowcount == 0
        if duplicate:
            # 幂等命中：不再改余额，回读值应等于当前授予额度。
            expected = int(row["granted"])
        else:
            if desired < int(row["consumed"]):
                raise ApiError(
                    409, "QUOTA_BELOW_CONSUMED",
                    f"调整后授予额度 {desired} 小于已消耗 {row['consumed']}，请先处理已用额度",
                )
            expected = desired
            hard_limit = max(int(row["hard_limit"]), expected)
            updated = connection.execute(
                """UPDATE mt_quota_balances SET granted=?,hard_limit=?,updated_at_ms=?
                WHERE org_id=? AND unit=? AND period_start_ms=? AND granted=?""",
                (expected, hard_limit, at, org_id, payload.unit, row["period_start_ms"],
                 row["granted"]),
            )
            if updated.rowcount != 1:
                raise ApiError(409, "QUOTA_CONFLICT", "额度被其他操作修改，请重试")
            write_audit(
                connection, org_id=org_id, actor_type="admin", actor_id=actor,
                action="quota.admin_adjust", object_type="quota_balance",
                object_id=f"{org_id}:{payload.unit}:{row['period_start_ms']}",
                before={"granted": before["granted"], "consumed": before["consumed"],
                        "hard_limit": before["hard_limit"]},
                after={"granted": expected, "consumed": before["consumed"],
                       "hard_limit": hard_limit, "delta": payload.delta, "reason": payload.reason},
            )
        after = connection.execute(
            """SELECT unit,period_start_ms,period_end_ms,granted,consumed,soft_limit,hard_limit,overage_policy
            FROM mt_quota_balances WHERE org_id=? AND unit=? AND period_start_ms=?""",
            (org_id, payload.unit, row["period_start_ms"]),
        ).fetchone()
        _check(int(after["granted"]) == expected, "QUOTA_READBACK",
               f"额度回读为 {after['granted']}，期望 {expected}")
        result = dict(after)
    return {"quota": result, "duplicate": duplicate, "source_id": source_id}


@router.post("/orgs/{org_id}/rpm")
def update_rpm(org_id: str, payload: RpmInput, request: Request,
               identity: dict = Depends(require_roles(*WRITE_ROLES))):
    """调整组织/用户/单把网关密钥的 RPM；只改 gw_api_keys.rpm，不建表不改结构。"""
    db = database(request)
    actor = identity["admin_user_id"]
    with db.transaction() as connection:
        if not _gateway_keys_ready(connection, db.dialect):
            raise ApiError(503, "GATEWAY_NOT_READY", "网关密钥表尚未创建，无法调整 RPM")
        tier = tier_gate.resolve_org_tier(connection, org_id)
        if payload.rpm > tier["rpm"]:
            raise ApiError(
                403, "TIER_RPM_EXCEEDED",
                f"{tier['name']}档 RPM 上限为 {tier['rpm']}，不能调到 {payload.rpm}",
            )
        if payload.key_id:
            where, params = "id=? AND org_id=?", (payload.key_id, org_id)
        elif payload.user_id:
            where, params = "user_id=? AND org_id=? AND revoked_at_ms IS NULL", (payload.user_id, org_id)
        else:
            where, params = "org_id=? AND revoked_at_ms IS NULL", (org_id,)
        rows = connection.execute(
            f"SELECT {GATEWAY_KEY_COLUMNS} FROM gw_api_keys WHERE {where} ORDER BY created_at_ms DESC",
            params,
        ).fetchall()
        if not rows:
            raise ApiError(404, "KEY_NOT_FOUND", "没有匹配的网关密钥")
        before = [{"id": row["id"], "user_id": row["user_id"], "rpm": row["rpm"]} for row in rows]
        updated = connection.execute(
            f"UPDATE gw_api_keys SET rpm=? WHERE {where}", (payload.rpm, *params)
        )
        if updated.rowcount != len(rows):
            raise ApiError(409, "RPM_CONFLICT", "RPM 更新行数与预期不一致，请重试")
        after_rows = connection.execute(
            f"SELECT {GATEWAY_KEY_COLUMNS} FROM gw_api_keys WHERE {where} ORDER BY created_at_ms DESC",
            params,
        ).fetchall()
        _check(all(int(row["rpm"]) == payload.rpm for row in after_rows), "RPM_READBACK",
               "RPM 回读值与请求不一致")
        write_audit(
            connection, org_id=org_id, actor_type="admin", actor_id=actor,
            action="key.rpm_update", object_type="api_key",
            object_id=payload.key_id or payload.user_id or org_id,
            before={"keys": before}, after={"keys": [
                {"id": row["id"], "user_id": row["user_id"], "rpm": row["rpm"]} for row in after_rows
            ]},
        )
        result_keys = [dict(row) for row in after_rows]
    return {"keys": result_keys, "updated": len(result_keys)}


@router.post("/orgs/{org_id}/balance/topup")
def topup(org_id: str, payload: TopupInput, request: Request,
          identity: dict = Depends(require_roles(*WRITE_ROLES))):
    actor = identity["admin_user_id"]
    key = payload.idempotency_key or f"admin-topup-{uuid.uuid4().hex}"
    with database(request).transaction() as connection:
        before = accounts.balance_of(connection, org_id)["balance_minor"]
        result = accounts.topup(connection, org_id=org_id, amount_minor=payload.amount_minor,
                                idempotency_key=key, actor_type="admin", actor_id=actor, memo=payload.memo)
        after = accounts.balance_of(connection, org_id)["balance_minor"]
        if result["duplicate"]:
            _check(after == before, "TOPUP_DUPLICATE_MUTATED", "重复充值改变了余额")
        else:
            _check(after == before + payload.amount_minor,
                   "TOPUP_READBACK", f"充值回读不一致 before={before} after={after}")
        write_audit(connection, org_id=org_id, actor_type="admin", actor_id=actor, action="balance.topup",
                    object_type="account", object_id=accounts.org_account_id(org_id),
                    before={"balance_minor": before}, after={"balance_minor": after, "amount_minor": payload.amount_minor,
                                                              "idempotency_key": key, "duplicate": result["duplicate"]})
    return {"org_id": org_id, "balance_minor": after, "duplicate": result["duplicate"], "idempotency_key": key}


@router.post("/orgs/{org_id}/balance/adjust")
def adjust(org_id: str, payload: AdjustInput, request: Request,
           identity: dict = Depends(require_roles(*WRITE_ROLES))):
    if payload.delta_minor == 0:
        raise ApiError(422, "ADJUST_AMOUNT_INVALID", "调账金额不能为 0")
    actor = identity["admin_user_id"]
    key = f"admin-adjust-{uuid.uuid4().hex}"
    with database(request).transaction() as connection:
        before = accounts.balance_of(connection, org_id)["balance_minor"]
        result = accounts.adjust(connection, org_id=org_id, delta_minor=payload.delta_minor,
                                 idempotency_key=key, reason=payload.reason, actor_type="admin",
                                 actor_id=actor, memo=payload.reason)
        after = accounts.balance_of(connection, org_id)["balance_minor"]
        _check(after == before + payload.delta_minor, "ADJUST_READBACK",
               f"调账回读不一致 before={before} delta={payload.delta_minor} after={after}")
        write_audit(connection, org_id=org_id, actor_type="admin", actor_id=actor, action="balance.adjust",
                    object_type="account", object_id=accounts.org_account_id(org_id),
                    before={"balance_minor": before}, after={"balance_minor": after, "delta_minor": payload.delta_minor,
                                                              "reason": payload.reason,
                                                              "reason_code": payload.reason_code,
                                                              "entry_group": result["entry_group"]})
    return {"org_id": org_id, "balance_minor": after, "delta_minor": payload.delta_minor,
            "reason_code": payload.reason_code}


@router.get("/orders")
def list_orders(request: Request, response: Response, status: str = "", org_id: str = "",
                paging: Paging = Depends(), _: dict = Depends(require_roles(*WRITE_ROLES))):
    status = check_status(status, ORDER_STATUSES)
    service = PaymentService(database(request), sandbox_secret="unused")
    with database(request).connection() as connection:
        paging.headers(response, service.count_orders(
            connection, org_id=org_id or None, status=status or None,
        ))
        return service.list_orders(
            connection, org_id=org_id or None, status=status or None,
            limit=paging.limit, offset=paging.offset,
        )


@router.get("/orders/{order_id}")
def order_detail(order_id: str, request: Request, _: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).connection() as connection:
        order = dict(_order(connection, order_id))
        order["status_label"] = order_state.LABELS.get(order["status"], order["status"])
        order["transitions"] = [dict(row) for row in connection.execute(
            "SELECT * FROM mt_order_transitions WHERE order_id=? ORDER BY created_at_ms,id", (order_id,)).fetchall()]
        order["payment_events"] = [dict(row) for row in connection.execute(
            "SELECT * FROM mt_payment_events WHERE order_id=? ORDER BY received_at_ms,event_id", (order_id,)).fetchall()]
        order["receipts"] = [dict(row) for row in connection.execute(
            "SELECT * FROM mt_fulfillment_receipts WHERE order_id=? ORDER BY created_at_ms,id", (order_id,)).fetchall()]
        order["refunds"] = [dict(row) for row in connection.execute(
            "SELECT * FROM mt_refunds WHERE order_id=? ORDER BY created_at_ms,id", (order_id,)).fetchall()]
        order["coupons"] = [dict(row) for row in connection.execute(
            "SELECT * FROM mt_coupon_redemptions WHERE order_id=?", (order_id,)).fetchall()]
        order["sandbox_warning"] = SANDBOX_WARNING
    return order


@router.post("/orders")
def create_order(payload: AdminOrderInput, request: Request,
                 identity: dict = Depends(require_roles(*WRITE_ROLES))):
    service = payment_service(request)
    with database(request).transaction() as connection:
        user_id = _order_owner(connection, payload.org_id)
    order = service.create_order(
        user_id=user_id, org_id=payload.org_id, plan_code=payload.plan_code, provider="sandbox",
        idempotency_key=f"admin-{uuid.uuid4().hex}", base_url="http://admin.local",
        coupon_codes=payload.coupon_codes, use_balance=payload.use_balance,
        # 后台可人工开通团队/企业合同档；自助入口仍由 PLAN_NOT_SELF_SERVE 拦截。
        self_serve=False,
    )
    with database(request).transaction() as connection:
        row = _order(connection, order["id"])
        _check(row["status"] in {"pending", "paid"}, "ORDER_CREATE_READBACK", "订单创建后状态异常")
        write_audit(connection, org_id=payload.org_id, actor_type="admin", actor_id=identity["admin_user_id"],
                    action="order.admin_create", object_type="order", object_id=order["id"],
                    after={"plan_code": payload.plan_code, "status": row["status"],
                           "coupon_codes": payload.coupon_codes, "use_balance": payload.use_balance})
    return {"order": dict(row), "channel": {"mode": "sandbox", "warning": SANDBOX_WARNING}}


@router.post("/orders/{order_id}/sandbox-pay")
def sandbox_pay(order_id: str, request: Request, identity: dict = Depends(require_roles(*WRITE_ROLES))):
    service = payment_service(request)
    provider = service._sandbox()
    with database(request).connection() as connection:
        order = _order(connection, order_id)
        if order["status"] != "pending":
            raise ApiError(409, "ORDER_STATE_CONFLICT", "只有待支付订单可以沙箱支付")
        order_dict = dict(order)
    headers, body = provider.callback(order_dict, f"admin-{uuid.uuid4().hex}", "paid")
    result = service.process_callback("sandbox", headers, body)
    with database(request).transaction() as connection:
        row = _order(connection, order_id)
        _check(row["status"] == "paid", "PAY_READBACK", f"支付后状态回读为 {row['status']}")
        write_audit(connection, org_id=row["org_id"], actor_type="admin", actor_id=identity["admin_user_id"],
                    action="order.sandbox_pay", object_type="order", object_id=order_id,
                    before={"status": "pending"}, after={"status": row["status"], "duplicate": result["duplicate"]})
    return {"order": dict(row), "duplicate": result["duplicate"], "channel": {"mode": "sandbox", "warning": SANDBOX_WARNING}}


@router.post("/orders/{order_id}/refund")
def refund_order(order_id: str, request: Request, identity: dict = Depends(require_roles(*WRITE_ROLES))):
    service = payment_service(request)
    with database(request).connection() as connection:
        order = _order(connection, order_id)
        if order["status"] != "paid":
            raise ApiError(409, "ORDER_STATE_CONFLICT", "只有已支付订单可以退款")
        if int(order["refunded_amount_minor"] or 0) > 0:
            # 已有部分退款时再走全额退款会把已退金额重复退一次；余量请用 refund-partial。
            raise ApiError(409, "ORDER_PARTIALLY_REFUNDED", "订单已有部分退款，请用部分退款接口退剩余金额")
        order_dict = dict(order)
    if order_dict["provider"] == "wechat":
        refunded = service.refund_via_channel(
            order_id, actor_type="admin", actor_id=identity["admin_user_id"], reason="后台全额退款",
        )
        with database(request).transaction() as connection:
            write_audit(connection, org_id=order_dict["org_id"], actor_type="admin",
                        actor_id=identity["admin_user_id"], action="order.admin_refund",
                        object_type="order", object_id=order_id, before={"status": "paid"},
                        after={"status": refunded["status"], "channel": "wechat",
                               "refunded_minor": refunded["refunded_amount_minor"]})
        return {"order": refunded, "duplicate": False, "channel": {"mode": "wechat"}}
    provider = service._sandbox()
    headers, body = provider.callback(order_dict, f"admin-refund-{uuid.uuid4().hex}", "refunded")
    result = service.process_callback("sandbox", headers, body)
    with database(request).transaction() as connection:
        row = _order(connection, order_id)
        _check(row["status"] == "refunded", "REFUND_READBACK", f"退款后状态回读为 {row['status']}")
        receipts_count = connection.execute(
            "SELECT COUNT(*) AS n FROM mt_fulfillment_receipts WHERE order_id=? AND action='revoke'", (order_id,)
        ).fetchone()["n"]
        _check(receipts_count >= 1, "REFUND_RECEIPT_MISSING", "退款缺少权益回收回执")
        write_audit(connection, org_id=row["org_id"], actor_type="admin", actor_id=identity["admin_user_id"],
                    action="order.admin_refund", object_type="order", object_id=order_id,
                    before={"status": "paid"}, after={"status": row["status"], "refunded_minor": row["refunded_amount_minor"]})
    return {"order": dict(row), "duplicate": result["duplicate"], "channel": {"mode": "sandbox", "warning": SANDBOX_WARNING}}


@router.post("/orders/{order_id}/refund-partial")
def refund_order_partial(order_id: str, payload: PartialRefundInput, request: Request,
                         identity: dict = Depends(require_roles(*WRITE_ROLES))):
    """订单部分退款：退回组织余额，累计等于应付时收口为全额退款。

    与全额退款（走渠道回调）不同，这里不触发外部渠道，只做余额入账 + 回执 + 审计；
    累计退满时复用同一套权益回收（撤销权益、回收未用额度、撤销功能授权）。
    """
    actor = identity["admin_user_id"]
    supplied_key = payload.idempotency_key.strip()
    key = supplied_key or f"admin-partial-refund-{order_id}-{uuid.uuid4().hex}"
    at = now_ms()
    with database(request).transaction() as connection:
        # 锁定订单行（MySQL InnoDB）；SQLite 的 BEGIN IMMEDIATE 已在事务开始
        # 时取得数据库写锁。不能先在无锁连接上读累计退款再写，否则并发请求
        # 会各自基于旧值入账并覆盖更新。
        for_update = "" if getattr(connection, "dialect", "sqlite") == "sqlite" else " FOR UPDATE"
        order = connection.execute(
            f"SELECT * FROM mt_orders WHERE id=?{for_update}", (order_id,)
        ).fetchone()
        if order is None:
            raise ApiError(404, "ORDER_NOT_FOUND", "订单不存在")
        if supplied_key:
            prior = connection.execute(
                "SELECT * FROM mt_refunds WHERE order_id=? AND provider_ref=?",
                (order_id, key),
            ).fetchone()
            if prior is not None:
                if int(prior["amount_minor"]) != payload.amount_minor:
                    raise ApiError(409, "REFUND_IDEMPOTENCY_CONFLICT", "同一退款幂等键不能用于不同金额")
                row = _order(connection, order_id)
                refunded = int(row["refunded_amount_minor"] or 0)
                payable = int(row["payable_minor"])
                write_audit(
                    connection, org_id=row["org_id"], actor_type="admin", actor_id=actor,
                    action="order.partial_refund.replay", object_type="order", object_id=order_id,
                    after={"refunded_minor": refunded, "idempotency_key": key},
                )
                return {
                    "order": dict(row), "refunded_minor": refunded,
                    "remaining_minor": max(0, payable - refunded),
                    "fully_refunded": row["status"] == "refunded", "duplicate": True,
                }
        if order["status"] != "paid":
            raise ApiError(409, "ORDER_NOT_REFUNDABLE", "只有已支付订单可以部分退款")
        payable = int(order["payable_minor"])
        already = int(order["refunded_amount_minor"] or 0)
        remaining = payable - already
        if payload.amount_minor > remaining:
            raise ApiError(409, "REFUND_EXCEEDS_PAYABLE", f"最多还能退 {max(0, remaining)} 分")
        entitlement = connection.execute(
            "SELECT * FROM mt_entitlements WHERE source_order_id=? AND status='active'", (order_id,),
        ).fetchone()
        plan = connection.execute(
            "SELECT * FROM mt_plans WHERE code=? AND version=?", (order["plan_code"], order["plan_version"]),
        ).fetchone()
        # 账本幂等键的唯一范围是全局 (account,idempotency_key)，必须把 order_id
        # 纳入命名空间；mt_refunds 的 (order_id,provider_ref) 唯一范围不能代替它。
        ledger_namespace = f"{order_id}:{key}".encode("utf-8")
        ledger_key = f"partial-refund:{hashlib.sha256(ledger_namespace).hexdigest()}"
        accounts.refund_to_balance(
            connection, org_id=order["org_id"], amount_minor=payload.amount_minor,
            idempotency_key=ledger_key, source_type="order_partial_refund", source_id=order_id,
            actor_type="admin", actor_id=actor, memo=payload.reason or "订单部分退款", at_ms=at,
        )
        receipts.record_refund(
            connection, order=order, entitlement_id=entitlement["id"] if entitlement else None,
            channel="balance", amount_minor=payload.amount_minor, plan=plan, at_ms=at,
            actor_type="admin", actor_id=actor, reason=payload.reason or "订单部分退款",
            provider_ref=key,
        )
        refunded = already + payload.amount_minor
        updated = connection.execute(
            "UPDATE mt_orders SET refunded_amount_minor=?,updated_at_ms=? "
            "WHERE id=? AND refunded_amount_minor=? AND refunded_amount_minor+?<=payable_minor",
            (refunded, at, order_id, already, payload.amount_minor),
        )
        if updated.rowcount != 1:
            raise ApiError(409, "REFUND_CONFLICT", "订单退款金额已被其他操作修改，请重试")
        fully_refunded = refunded >= payable
        if fully_refunded:
            order_state.transition(connection, order, "refunded", actor_type="admin",
                                   actor_id=actor, reason=payload.reason or "部分退款累计等于应付", at_ms=at)
            connection.execute("UPDATE mt_orders SET refunded_at_ms=? WHERE id=?", (at, order_id))
            if entitlement is not None:
                connection.execute(
                    "UPDATE mt_entitlements SET status='revoked',revoked_at_ms=? WHERE id=?",
                    (at, entitlement["id"]),
                )
                QuotaService.recover_grant(connection, order, plan, at)
            features.revoke_source(connection, source_type="order", source_id=order_id,
                                   actor_id=actor, reason="refund", at_ms=at)
            receipts.record(
                connection, order=order, entitlement_id=entitlement["id"] if entitlement else None,
                action="revoke", plan=plan,
                feature_keys=features.plan_feature_keys(connection, plan) if plan else [],
                status="revoked", detail={"partial_total_minor": refunded, "reason": payload.reason}, at_ms=at,
            )
        row = _order(connection, order_id)
        _check(int(row["refunded_amount_minor"]) == refunded,
               "PARTIAL_REFUND_READBACK", "部分退款后金额回读不一致")
        write_audit(
            connection, org_id=row["org_id"], actor_type="admin", actor_id=actor,
            action="order.partial_refund", object_type="order", object_id=order_id,
            before={"refunded_minor": already},
            after={"refunded_minor": refunded, "fully_refunded": fully_refunded, "idempotency_key": key},
        )
    return {
        "order": dict(row), "refunded_minor": refunded,
        "remaining_minor": payable - refunded, "fully_refunded": fully_refunded,
        "duplicate": False,
    }


@router.post("/login-limits/unlock")
def unlock_login_limit(payload: LoginUnlockInput, request: Request,
                       identity: dict = Depends(require_roles(*WRITE_ROLES))):
    """解除某个 (邮箱, 来源 IP) 的登录失败锁定；键是哈希，必须给全两维。"""
    from app.multitenant.auth import AuthService

    settings = request.app.state.settings
    result = AuthService(database(request), privacy_salt=settings.privacy_salt).clear_login_limit(
        payload.email, payload.client_ip,
    )
    with database(request).transaction() as connection:
        write_audit(
            connection, org_id=None, actor_type="admin", actor_id=identity["admin_user_id"],
            action="login_limit.unlock", object_type="login_rate_limit",
            object_id=f"{result['email']}@{result['client_ip']}",
            before={"failure_count": result["failure_count"],
                    "locked_until_ms": result["locked_until_ms"]},
            after={"cleared": result["cleared"]},
        )
    return result


@router.post("/users/{user_id}/verify-email")
def admin_verify_email(user_id: str, request: Request,
                       identity: dict = Depends(require_roles(*WRITE_ROLES))):
    """人工标记邮箱已验证（邮件通道故障时的兜底）。"""
    with database(request).transaction() as connection:
        user = connection.execute("SELECT * FROM mt_users WHERE id=?", (user_id,)).fetchone()
        if user is None:
            raise ApiError(404, "USER_NOT_FOUND", "用户不存在")
        if user["email_verified_at_ms"] is not None:
            raise ApiError(409, "EMAIL_ALREADY_VERIFIED", "该邮箱已经验证过")
        at = now_ms()
        connection.execute(
            "UPDATE mt_users SET email_verified_at_ms=?,updated_at_ms=? WHERE id=?", (at, at, user_id),
        )
        after = connection.execute("SELECT * FROM mt_users WHERE id=?", (user_id,)).fetchone()
        _check(after["email_verified_at_ms"] is not None, "EMAIL_VERIFY_READBACK", "邮箱验证状态回读为空")
        write_audit(
            connection, org_id=None, actor_type="admin", actor_id=identity["admin_user_id"],
            action="user.email.verify", object_type="user", object_id=user_id,
            before={"email_verified_at_ms": None}, after={"email_verified_at_ms": at, "email": after["email"]},
        )
    return {"user": public_user(after)}


@router.post("/orgs/{org_id}/owner")
def transfer_org_owner(org_id: str, payload: OwnerTransferInput, request: Request,
                       identity: dict = Depends(require_roles(*WRITE_ROLES))):
    """把组织 owner 转给现有成员：旧 owner 降为 admin，目标成员升为 owner。"""
    target = payload.user_id
    with database(request).transaction() as connection:
        if connection.execute("SELECT 1 FROM mt_orgs WHERE id=?", (org_id,)).fetchone() is None:
            raise ApiError(404, "ORG_NOT_FOUND", "组织不存在")
        membership = connection.execute(
            "SELECT role FROM mt_memberships WHERE org_id=? AND user_id=?", (org_id, target),
        ).fetchone()
        if membership is None:
            raise ApiError(404, "MEMBER_NOT_FOUND", "目标用户不是该组织成员")
        owners = [row["user_id"] for row in connection.execute(
            "SELECT user_id FROM mt_memberships WHERE org_id=? AND role='owner'", (org_id,),
        ).fetchall()]
        if owners == [target]:
            raise ApiError(409, "OWNER_ALREADY_SET", "目标成员已经是唯一 owner")
        before_role = membership["role"]
        for previous in owners:
            if previous != target:
                connection.execute(
                    "UPDATE mt_memberships SET role='admin' WHERE org_id=? AND user_id=?",
                    (org_id, previous),
                )
        connection.execute(
            "UPDATE mt_memberships SET role='owner' WHERE org_id=? AND user_id=?", (org_id, target),
        )
        after = connection.execute(
            "SELECT role FROM mt_memberships WHERE org_id=? AND user_id=?", (org_id, target),
        ).fetchone()
        _check(after["role"] == "owner", "OWNER_TRANSFER_READBACK", "所有权转移后角色回读不是 owner")
        write_audit(
            connection, org_id=org_id, actor_type="admin", actor_id=identity["admin_user_id"],
            action="org.owner.transfer", object_type="membership", object_id=f"{org_id}:{target}",
            before={"owner_user_id": owners, "target_role": before_role},
            after={"owner_user_id": target, "demoted": [u for u in owners if u != target]},
        )
    return {"org_id": org_id, "owner_user_id": target, "demoted": [u for u in owners if u != target]}


@router.delete("/orgs/{org_id}/members/{user_id}")
def remove_org_member(org_id: str, user_id: str, request: Request,
                      identity: dict = Depends(require_roles(*WRITE_ROLES))):
    """移除组织成员；唯一 owner 不能被移除（必须先转移所有权）。"""
    with database(request).transaction() as connection:
        if connection.execute("SELECT 1 FROM mt_orgs WHERE id=?", (org_id,)).fetchone() is None:
            raise ApiError(404, "ORG_NOT_FOUND", "组织不存在")
        membership = connection.execute(
            "SELECT role FROM mt_memberships WHERE org_id=? AND user_id=?", (org_id, user_id),
        ).fetchone()
        if membership is None:
            raise ApiError(404, "MEMBER_NOT_FOUND", "该用户不是组织成员")
        if membership["role"] == "owner":
            owners = connection.execute(
                "SELECT COUNT(*) AS n FROM mt_memberships WHERE org_id=? AND role='owner'", (org_id,),
            ).fetchone()["n"]
            if int(owners) <= 1:
                raise ApiError(409, "LAST_OWNER", "不能移除唯一 owner，请先转移所有权")
        connection.execute("DELETE FROM mt_memberships WHERE org_id=? AND user_id=?", (org_id, user_id))
        _check(connection.execute(
            "SELECT 1 FROM mt_memberships WHERE org_id=? AND user_id=?", (org_id, user_id),
        ).fetchone() is None, "MEMBER_REMOVE_READBACK", "移除成员后记录仍存在")
        write_audit(
            connection, org_id=org_id, actor_type="admin", actor_id=identity["admin_user_id"],
            action="org.member.remove", object_type="membership", object_id=f"{org_id}:{user_id}",
            before={"role": membership["role"]}, after={"removed": True},
        )
    return {"org_id": org_id, "user_id": user_id, "removed": True}


@router.post("/reset-cards/{card_id}/revoke")
def revoke_reset_card(card_id: str, request: Request,
                      identity: dict = Depends(require_roles(*WRITE_ROLES))):
    """作废一张未使用的重置卡（与 `/api/admin/rewards/cards/{id}/revoke` 同一口径）。"""
    with database(request).transaction() as connection:
        return rewards.revoke_card(connection, card_id, actor=identity["admin_user_id"])


@router.post("/orders/{order_id}/cancel")
def cancel_order(order_id: str, request: Request, reason: str = "后台取消",
                 identity: dict = Depends(require_roles(*WRITE_ROLES))):
    service = payment_service(request)
    result = service.cancel_order(order_id, actor_type="admin", actor_id=identity["admin_user_id"], reason=reason)
    with database(request).connection() as connection:
        row = _order(connection, order_id)
        _check(row["status"] == "cancelled", "CANCEL_READBACK", f"取消后状态回读为 {row['status']}")
    return {"order": result}


@router.get("/coupons")
def list_coupons(request: Request, response: Response, paging: Paging = Depends(),
                 _: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).connection() as connection:
        total = int(connection.execute("SELECT COUNT(*) AS n FROM mt_coupons").fetchone()["n"])
        paging.headers(response, total)
        rows = connection.execute(
            "SELECT * FROM mt_coupons ORDER BY created_at_ms DESC,code LIMIT ? OFFSET ?",
            (paging.limit, paging.offset),
        ).fetchall()
    return [dict(row) for row in rows]


@router.post("/coupons")
def create_coupon(payload: CouponInput, request: Request, identity: dict = Depends(require_roles(*WRITE_ROLES))):
    code = coupons.normalize(payload.code)
    if payload.valid_to_ms <= payload.valid_from_ms:
        raise ApiError(422, "COUPON_WINDOW_INVALID", "有效期结束必须晚于开始")
    with database(request).transaction() as connection:
        if connection.execute("SELECT 1 FROM mt_coupons WHERE code=?", (code,)).fetchone():
            raise ApiError(409, "COUPON_EXISTS", "优惠码已存在")
        connection.execute(
            """INSERT INTO mt_coupons
            (code,name,kind,value,currency,min_amount_minor,max_discount_minor,valid_from_ms,valid_to_ms,
             total_limit,per_user_limit,used_count,stack_group,stackable,active,created_by,created_at_ms,updated_at_ms)
            VALUES(?,?,?,?,'CNY',?,?,?,?,?,?,0,?,?,?,?,?,?)""",
            (code, payload.name, payload.kind, payload.value, payload.min_amount_minor,
             payload.max_discount_minor, payload.valid_from_ms, payload.valid_to_ms, payload.total_limit,
             payload.per_user_limit, payload.stack_group, SQL_TRUE if payload.stackable else SQL_FALSE,
             SQL_TRUE if payload.active else SQL_FALSE, identity["admin_user_id"], now_ms(), now_ms()),
        )
        row = connection.execute("SELECT * FROM mt_coupons WHERE code=?", (code,)).fetchone()
        _check(row is not None and row["kind"] == payload.kind and row["value"] == payload.value,
               "COUPON_READBACK", "优惠码写入后回读不一致")
        write_audit(connection, org_id=None, actor_type="admin", actor_id=identity["admin_user_id"],
                    action="coupon.create", object_type="coupon", object_id=code,
                    after={"kind": payload.kind, "value": payload.value, "per_user_limit": payload.per_user_limit,
                           "total_limit": payload.total_limit, "stackable": payload.stackable})
    return dict(row)


@router.post("/coupons/{code}/disable")
def disable_coupon(code: str, request: Request, identity: dict = Depends(require_roles(*WRITE_ROLES))):
    normalized = coupons.normalize(code)
    with database(request).transaction() as connection:
        cursor = connection.execute("UPDATE mt_coupons SET active=0,updated_at_ms=? WHERE code=?", (now_ms(), normalized))
        if cursor.rowcount != 1:
            raise ApiError(404, "COUPON_NOT_FOUND", "优惠码不存在")
        row = connection.execute("SELECT * FROM mt_coupons WHERE code=?", (normalized,)).fetchone()
        _check(row["active"] == 0, "COUPON_DISABLE_READBACK", "停用后回读仍为启用")
        write_audit(connection, org_id=None, actor_type="admin", actor_id=identity["admin_user_id"],
                    action="coupon.disable", object_type="coupon", object_id=normalized)
    return dict(row)


@router.get("/coupons/quote")
def quote_coupons(request: Request, org_id: str, amount_minor: int = Query(ge=0),
                  codes: list[str] = Query(default=[]), _: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).connection() as connection:
        return coupons.quote(connection, codes, org_id, amount_minor)


@router.get("/trials")
def list_trials(request: Request, response: Response, paging: Paging = Depends(),
                _: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).connection() as connection:
        total = int(connection.execute("SELECT COUNT(*) AS n FROM mt_trials").fetchone()["n"])
        paging.headers(response, total)
        rows = connection.execute(
            """SELECT t.*,o.name AS org_name FROM mt_trials t JOIN mt_orgs o ON o.id=t.org_id
            ORDER BY t.created_at_ms DESC,t.id LIMIT ? OFFSET ?""",
            (paging.limit, paging.offset),
        ).fetchall()
    return [dict(row) for row in rows]


@router.get("/registration-gift")
def get_registration_gift(request: Request,
                          _: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).connection() as connection:
        return trials.registration_gift_settings(connection)


@router.put("/registration-gift")
def put_registration_gift(payload: RegistrationGiftInput, request: Request,
                          identity: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).transaction() as connection:
        settings = trials.update_registration_gift(
            connection, value=payload.model_dump(), actor_id=identity["admin_user_id"],
            reason=payload.reason,
        )
        readback = trials.registration_gift_settings(connection)
        _check(readback["enabled"] == settings["enabled"]
               and readback["days"] == settings["days"]
               and readback["plan_code"] == settings["plan_code"]
               and readback["feature_keys"] == settings["feature_keys"],
               "REGISTRATION_GIFT_READBACK", "注册赠礼配置回读不一致")
    return {"settings": readback}


@router.post("/users/{user_id}/gift")
def gift_user_membership(user_id: str, payload: UserGiftInput, request: Request,
                         identity: dict = Depends(require_roles(*WRITE_ROLES))):
    """给指定用户的组织赠送限期会员与可选能力。

    与 ``POST /trials`` 的区别：入口以用户为中心；已有有效试用/赠送时仍可
    再送一笔（``allow_concurrent``），每笔独立到期、独立回收。多组织成员必须
    在请求里带 org_id；唯一组织时可省略，避免管理员误送到别的组织。
    """
    if payload.user_id and payload.user_id != user_id:
        raise ApiError(422, "USER_ID_CONFLICT", "路径 user_id 与请求体不一致")
    with database(request).transaction() as connection:
        user = connection.execute("SELECT * FROM mt_users WHERE id=?", (user_id,)).fetchone()
        if user is None:
            raise ApiError(404, "USER_NOT_FOUND", "用户不存在")
        memberships = connection.execute(
            "SELECT org_id,role FROM mt_memberships WHERE user_id=? ORDER BY org_id", (user_id,),
        ).fetchall()
        if not memberships:
            raise ApiError(409, "USER_HAS_NO_ORG", "该用户尚未归属任何组织，无法赠送")
        org_ids = {row["org_id"] for row in memberships}
        if payload.org_id:
            if payload.org_id not in org_ids:
                raise ApiError(403, "ORG_NOT_MEMBER", "目标用户不属于指定组织")
            org_id = payload.org_id
        elif len(org_ids) == 1:
            org_id = next(iter(org_ids))
        else:
            raise ApiError(409, "ORG_ID_REQUIRED", "该用户有多个组织，请明确选择 org_id")
        result = trials.grant(
            connection, org_id=org_id, plan_code=payload.plan_code, days=payload.days,
            granted_by=identity["admin_user_id"], actor_id=identity["admin_user_id"],
            reason=payload.reason, allow_concurrent=True,
        )
        extra_features = []
        ends_at = int(result["trial"]["ends_at_ms"])
        for feature_key in dict.fromkeys(payload.feature_keys):
            row = features.grant(
                connection, subject_type="org", subject_id=org_id, feature_key=feature_key,
                value={"enabled": True}, source_type="admin", source_id=result["trial"]["id"],
                ends_at_ms=ends_at, granted_by=identity["admin_user_id"], actor_type="admin",
                actor_id=identity["admin_user_id"], reason=payload.reason,
            )
            extra_features.append(row["feature_key"])
        write_audit(
            connection, org_id=org_id, actor_type="admin", actor_id=identity["admin_user_id"],
            action="user.membership.gift", object_type="user", object_id=user_id,
            after={"trial_id": result["trial"]["id"], "plan_code": payload.plan_code,
                   "days": payload.days, "ends_at_ms": ends_at,
                   "extra_features": extra_features, "reason": payload.reason},
        )
        readback = connection.execute(
            "SELECT * FROM mt_trials WHERE id=? AND org_id=? AND status='active'",
            (result["trial"]["id"], org_id),
        ).fetchone()
        _check(readback is not None and int(readback["ends_at_ms"]) == ends_at,
               "USER_GIFT_READBACK", "赠送记录回读不一致")
    return {
        "user": public_user(user), "org_id": org_id, "trial": dict(readback),
        "quota_grants": result["quota_grants"], "plan_features": result["feature_keys"],
        "extra_features": extra_features,
    }


@router.post("/trials")
def create_trial(payload: TrialInput, request: Request, identity: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).transaction() as connection:
        result = trials.grant(connection, org_id=payload.org_id, plan_code=payload.plan_code, days=payload.days,
                              granted_by=identity["admin_user_id"], actor_id=identity["admin_user_id"],
                              reason="后台发放试用")
        row = connection.execute("SELECT * FROM mt_trials WHERE id=?", (result["trial"]["id"],)).fetchone()
        _check(row is not None and row["status"] == "active", "TRIAL_READBACK", "试用发放后回读不是 active")
    return {"trial": dict(row), "quota_grants": result["quota_grants"], "feature_keys": result["feature_keys"]}


@router.post("/trials/{trial_id}/revoke")
def revoke_trial(trial_id: str, request: Request, identity: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).transaction() as connection:
        result = trials.revoke(connection, trial_id, actor_type="admin", actor_id=identity["admin_user_id"],
                               reason="后台撤销试用")
        row = connection.execute("SELECT * FROM mt_trials WHERE id=?", (trial_id,)).fetchone()
        _check(row["status"] == "revoked", "TRIAL_REVOKE_READBACK", "撤销后回读不是 revoked")
    return {"trial": dict(row), "quota_revoked": result.get("quota_revoked", {})}


@router.post("/trials/expire")
def expire_trials(request: Request, identity: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).transaction() as connection:
        expired = trials.expire_due(connection)
        for item in expired:
            write_audit(connection, org_id=item["trial"]["org_id"], actor_type="admin",
                        actor_id=identity["admin_user_id"], action="trial.expire",
                        object_type="trial", object_id=item["trial"]["id"])
    return {"expired": len(expired), "items": expired}


@router.get("/features/catalog")
def feature_catalog(request: Request, _: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).connection() as connection:
        return features.catalog(connection)


@router.get("/features")
def feature_effective(request: Request, org_id: str = "", user_id: str = "",
                      _: dict = Depends(require_roles(*WRITE_ROLES))):
    if not org_id:
        raise ApiError(422, "ORG_REQUIRED", "必须提供 org_id")
    with database(request).connection() as connection:
        return features.effective(connection, org_id=org_id, user_id=user_id or None)


@router.post("/features/grant")
def grant_feature(payload: FeatureGrantInput, request: Request,
                  identity: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).transaction() as connection:
        row = features.grant(
            connection, subject_type=payload.subject_type, subject_id=payload.subject_id,
            feature_key=payload.feature_key, value={"enabled": payload.enabled},
            source_type="admin", source_id="admin", ends_at_ms=payload.ends_at_ms,
            granted_by=identity["admin_user_id"], actor_type="admin", actor_id=identity["admin_user_id"],
            reason=payload.reason,
        )
        active = connection.execute(
            """SELECT * FROM mt_feature_grants WHERE subject_type=? AND subject_id=? AND feature_key=?
            AND source_type='admin' AND status='active' ORDER BY created_at_ms DESC LIMIT 1""",
            (payload.subject_type, payload.subject_id, payload.feature_key),
        ).fetchone()
        _check(active is not None and active["id"] == row["id"], "FEATURE_GRANT_READBACK", "能力授权回读不一致")
    return {"grant": active["id"], "feature_key": payload.feature_key, "subject_id": payload.subject_id}


@router.post("/features/revoke")
def revoke_feature(payload: FeatureRevokeInput, request: Request,
                   identity: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).transaction() as connection:
        result = features.revoke(
            connection, subject_type=payload.subject_type, subject_id=payload.subject_id,
            feature_key=payload.feature_key, source_type="admin", source_id="admin",
            granted_by=identity["admin_user_id"], actor_type="admin", actor_id=identity["admin_user_id"],
            reason=payload.reason,
        )
        active = connection.execute(
            """SELECT COUNT(*) AS n FROM mt_feature_grants WHERE subject_type=? AND subject_id=?
            AND feature_key=? AND source_type='admin' AND status='active'""",
            (payload.subject_type, payload.subject_id, payload.feature_key),
        ).fetchone()["n"]
        _check(active == 0, "FEATURE_REVOKE_READBACK", "撤销后仍存在 active 授权")
    return result


@router.get("/referrals")
def list_referrals(request: Request, response: Response, org_id: str = "", paging: Paging = Depends(),
                   _: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).connection() as connection:
        rows = referrals.list_referrals(connection, org_id=org_id or None)
    paging.headers(response, len(rows))
    return rows[paging.offset:paging.offset + paging.limit]


@router.get("/reconcile")
def reconcile(request: Request, _: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).connection() as connection:
        ledger = accounts.reconcile(connection)
        coupon_issues = coupons.reconcile(connection)
        order_status = [dict(row) for row in connection.execute(
            "SELECT status,COUNT(*) AS n FROM mt_orders GROUP BY status ORDER BY status").fetchall()]
        quota = [dict(row) for row in connection.execute(
            """SELECT b.org_id,b.unit,b.period_start_ms,b.granted,b.consumed,
            COALESCE((SELECT SUM(l.granted_delta) FROM mt_quota_ledger l
              WHERE l.org_id=b.org_id AND l.unit=b.unit AND l.period_start_ms=b.period_start_ms),0) AS ledger_granted
            FROM mt_quota_balances b ORDER BY b.org_id,b.unit LIMIT 500""").fetchall()]
        quota_issues = [
            {"type": "quota_granted", "org_id": item["org_id"], "unit": item["unit"],
             "balance": item["granted"], "ledger": item["ledger_granted"]}
            for item in quota if item["granted"] != item["ledger_granted"]
        ]
    return {
        "ok": ledger["ok"] and not coupon_issues and not quota_issues,
        "ledger": ledger, "coupon_issues": coupon_issues, "quota_issues": quota_issues,
        "quota": quota, "order_status": order_status,
    }


@router.get("/plans")
def list_plans(request: Request, _: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).connection() as connection:
        rows = connection.execute(
            "SELECT p.*,t.feature_keys_json AS tier_feature_keys_json,"
            "t.feature_denied_json AS tier_denied_json,t.scope AS tier_scope,"
            "t.price_cents AS tier_price_cents,t.rpm AS tier_rpm,"
            "t.max_concurrency AS tier_concurrency,t.key_limit AS tier_key_limit,"
            "t.allowed_models_json AS tier_models_json "
            "FROM mt_plans p LEFT JOIN license_tiers t ON t.id=p.tier_id ORDER BY p.code"
        ).fetchall()
    result = []
    for row in rows:
        item = dict(row)
        # 权益只看授权档；features_json 是缓存列，附带返回便于排查，不作为判定依据。
        item["features"] = json.loads(item.get("tier_feature_keys_json") or "[]")
        item["denied_features"] = json.loads(item.get("tier_denied_json") or "[]")
        item["features_source"] = "license_tiers.feature_keys_json"
        item["model_ids"] = json.loads(item.get("tier_models_json") or "[]")
        item["purchase_enabled"] = bool(
            item.get("tier_scope") == "individual" and item.get("tier_price_cents") is not None
            and int(item["tier_price_cents"]) > 0
        )
        # 组织档没有公示价格时是合同价，不是 0 元；后台表格与前台必须同一读法。
        item["contact_sales"] = bool(
            item.get("tier_scope") == "organization" and item.get("tier_price_cents") is None
        )
        # 额度单位必须显式返回，前端不再猜是 token 还是百万 token。
        item["token_quota_unit"] = "token"
        result.append(item)
    return result


@router.put("/plans/{code}")
def update_plan(code: str, payload: PlanAdminInput, request: Request,
                identity: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).transaction() as connection:
        before = connection.execute("SELECT * FROM mt_plans WHERE code=?", (code,)).fetchone()
        if before is None:
            raise ApiError(404, "PLAN_NOT_FOUND", "计划不存在")
        tier_id = before["tier_id"] if "tier_id" in before.keys() else None
        before_tier = connection.execute(
            "SELECT * FROM license_tiers WHERE id=?", (tier_id,)
        ).fetchone() if tier_id else None
        if payload.features is not None:
            chosen = list(dict.fromkeys(payload.features))
            for key in chosen:
                if connection.execute("SELECT 1 FROM mt_feature_catalog WHERE key=?", (key,)).fetchone() is None:
                    raise ApiError(404, "FEATURE_NOT_FOUND", f"能力未登记：{key}")
            if not tier_id:
                raise ApiError(409, "PLAN_TIER_MISSING", "该计划没有关联授权档，权益必须写在授权档上")
            features.set_tier_features(connection, tier_id, chosen)
            # 升档不能掉能力：写坏阶梯直接 409，并指出缺哪一条。
            features.assert_tier_monotonic(connection)
        # 权益唯一真源是 license_tiers.feature_keys_json；mt_plans.features_json 只是派生缓存，
        # 每次写入都按档位重算，避免两份数据各自漂移。
        if tier_id:
            features.sync_plan_features(connection, tier_id)
        features_json = connection.execute(
            "SELECT features_json FROM mt_plans WHERE code=?", (code,)
        ).fetchone()["features_json"]
        monthly_stars = int(before["monthly_stars"] or 0) if payload.monthly_stars is None else payload.monthly_stars
        monthly_reset_cards = (
            int(before["monthly_reset_cards"] or 0)
            if payload.monthly_reset_cards is None else payload.monthly_reset_cards
        )
        max_devices = int(before["max_devices"] or 1) if payload.max_devices is None else payload.max_devices
        device_limit_policy = (
            before["device_limit_policy"] if "device_limit_policy" in before.keys() else "reject"
        ) or "reject"
        if payload.device_limit_policy is not None:
            device_limit_policy = payload.device_limit_policy
        if device_limit_policy not in DEVICE_LIMIT_POLICIES:
            raise ApiError(422, "PLAN_DEVICE_POLICY_INVALID", f"未知的设备超限策略：{device_limit_policy}")
        reset_card_period = before["reset_card_period"] or "month"
        if payload.reset_card_period is not None:
            reset_card_period = payload.reset_card_period
        if reset_card_period not in RESET_CARD_PERIODS:
            raise ApiError(422, "PLAN_PERIOD_INVALID", f"未知的重置卡周期：{reset_card_period}")
        reset_card_interval = (
            int(before["reset_card_interval"] or DEFAULT_RESET_INTERVAL) if "reset_card_interval" in before.keys() else DEFAULT_RESET_INTERVAL
        )
        if payload.reset_card_interval is not None:
            reset_card_interval = payload.reset_card_interval
        if reset_card_period in {"day", "week", "month", "quarter", "year", "rolling"} and reset_card_interval < 1:
            raise ApiError(422, "PLAN_INTERVAL_INVALID", "发放周期为自然周期或滚动窗口时，间隔必须 ≥ 1")
        quota_period = before["quota_period"] or "month"
        if payload.quota_period is not None:
            quota_period = payload.quota_period
        if quota_period not in QUOTA_PERIODS:
            raise ApiError(422, "PLAN_QUOTA_PERIOD_INVALID", f"未知的额度重置周期：{quota_period}")
        token_quota = int(before["token_quota"])
        token_soft_limit = int(before["token_soft_limit"])
        token_hard_limit = int(before["token_hard_limit"])
        if payload.token_quota is not None:
            token_quota = payload.token_quota
            token_soft_limit = int(token_quota * SOFT_LIMIT_RATIO)
            token_hard_limit = token_quota
        name = before["name"] if payload.name is None else payload.name.strip()
        if not name:
            raise ApiError(422, "PLAN_NAME_INVALID", "档位名称不能为空")
        connection.execute(
            "UPDATE mt_plans SET name=?,price_minor=?,active=?,features_json=?,monthly_stars=?,"
            "monthly_reset_cards=?,max_devices=?,device_limit_policy=?,reset_card_period=?,"
            "reset_card_interval=?,quota_period=?,token_quota=?,token_soft_limit=?,token_hard_limit=?,"
            "updated_at_ms=? WHERE code=?",
            (name, payload.price_minor, 1 if payload.active else 0, features_json,
             monthly_stars, monthly_reset_cards, max_devices, device_limit_policy, reset_card_period,
             reset_card_interval, quota_period, token_quota, token_soft_limit, token_hard_limit,
             now_ms(), code),
        )
        tier_rpm = int((before_tier["rpm"] if before_tier is not None else None) or NON_NEGATIVE)
        tier_concurrency = int(
            (before_tier["max_concurrency"] if before_tier is not None else None) or NON_NEGATIVE
        )
        tier_key_limit = int(before_tier["key_limit"]) if before_tier is not None and before_tier["key_limit"] is not None else NON_NEGATIVE
        tier_models = json.loads(before_tier["allowed_models_json"] or "[]") if before_tier is not None else []
        if payload.rpm is not None:
            tier_rpm = payload.rpm
        if payload.concurrency is not None:
            tier_concurrency = payload.concurrency
        if payload.key_limit is not None:
            tier_key_limit = payload.key_limit
        if payload.model_ids is not None:
            tier_models = list(dict.fromkeys(payload.model_ids))
        if tier_id:
            # 价格同源：计划价写哪，档位展示价就写哪；企业合同价（null）保持 null。
            tier_price = payload.price_minor if before_tier is not None and before_tier["price_cents"] is not None else None
            connection.execute(
                "UPDATE license_tiers SET rpm=?,max_concurrency=?,key_limit=?,allowed_models_json=?"
                + (",price_cents=?" if tier_price is not None else "") + " WHERE id=?",
                (tier_rpm, tier_concurrency, tier_key_limit,
                 json.dumps(tier_models, ensure_ascii=False),
                 *((tier_price,) if tier_price is not None else ()), tier_id),
            )
        after = connection.execute("SELECT * FROM mt_plans WHERE code=?", (code,)).fetchone()
        _check(after["name"] == name and after["price_minor"] == payload.price_minor
               and after["features_json"] == features_json
               and after["monthly_stars"] == monthly_stars
               and after["monthly_reset_cards"] == monthly_reset_cards
               and after["max_devices"] == max_devices
               and after["device_limit_policy"] == device_limit_policy
               and after["reset_card_period"] == reset_card_period
               and after["reset_card_interval"] == reset_card_interval
               and after["quota_period"] == quota_period
               and after["token_quota"] == token_quota
               and after["token_hard_limit"] == token_hard_limit,
               "PLAN_READBACK", "计划更新后回读不一致")
        if tier_id:
            after_tier = connection.execute("SELECT * FROM license_tiers WHERE id=?", (tier_id,)).fetchone()
            _check(after_tier["rpm"] == tier_rpm
                   and after_tier["max_concurrency"] == tier_concurrency
                   and after_tier["key_limit"] == tier_key_limit
                   and json.loads(after_tier["allowed_models_json"] or "[]") == tier_models
                   and (before_tier is None or before_tier["price_cents"] is None
                        or after_tier["price_cents"] == payload.price_minor),
                   "PLAN_TIER_READBACK", "档位边界更新后回读不一致")
        write_audit(connection, org_id=None, actor_type="admin", actor_id=identity["admin_user_id"],
                    action="plan.update", object_type="plan", object_id=code,
                    before={"price_minor": before["price_minor"], "active": before["active"],
                            "features": before["features_json"],
                            "monthly_stars": before["monthly_stars"],
                            "monthly_reset_cards": before["monthly_reset_cards"],
                            "max_devices": before["max_devices"],
                            "device_limit_policy": before["device_limit_policy"]
                            if "device_limit_policy" in before.keys() else "reject",
                            "reset_card_period": before["reset_card_period"],
                            "reset_card_interval": before["reset_card_interval"]
                            if "reset_card_interval" in before.keys() else DEFAULT_RESET_INTERVAL,
                            "quota_period": before["quota_period"]},
                    after={"price_minor": after["price_minor"], "active": after["active"],
                           "features": after["features_json"],
                           "monthly_stars": after["monthly_stars"],
                           "monthly_reset_cards": after["monthly_reset_cards"],
                           "max_devices": after["max_devices"],
                           "device_limit_policy": after["device_limit_policy"],
                           "reset_card_period": after["reset_card_period"],
                           "reset_card_interval": after["reset_card_interval"],
                           "quota_period": after["quota_period"]})
    item = dict(after)
    item["features"] = json.loads(item.get("features_json") or "[]")
    return item


@router.get("/audit")
def audit(request: Request, response: Response, paging: Paging = Depends(),
          _: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).connection() as connection:
        paging.headers(response, int(
            connection.execute("SELECT COUNT(*) AS n FROM mt_audit_log").fetchone()["n"]
        ))
        rows = connection.execute(
            """SELECT id,org_id,actor_type,actor_id,action,object_type,object_id,request_id,
            before_json,after_json,result,created_at_ms FROM mt_audit_log
            ORDER BY created_at_ms DESC,id DESC LIMIT ? OFFSET ?""",
            (paging.limit, paging.offset),
        ).fetchall()
    return [dict(row) for row in rows]


# ---------------------------------------------------------------------------
# 权益编排（2026-11-14）：周期发卡 / 群体发卡 / 充值送
# ---------------------------------------------------------------------------


class PeriodGrantInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    org_ids: list[str] = Field(default_factory=list, max_length=5000)
    at_ms: int | None = None
    dry_run: bool = True


def _plan_or_404(connection, code: str):
    row = connection.execute("SELECT * FROM mt_plans WHERE code=?", (code,)).fetchone()
    if row is None:
        raise ApiError(404, "PLAN_NOT_FOUND", "计划不存在")
    return row


def _plan_org_ids(connection, plan_code: str, at_ms: int) -> list[str]:
    """当前持有该计划有效权益（含试用）且组织状态正常的组织。"""
    rows = connection.execute(
        """SELECT DISTINCT o.id AS id FROM mt_orgs o
        JOIN mt_entitlements e ON e.org_id=o.id
        WHERE o.status='active' AND e.status='active' AND e.plan_code=?
          AND e.starts_at_ms<=? AND (e.ends_at_ms IS NULL OR e.ends_at_ms>?)
        UNION
        SELECT DISTINCT o.id AS id FROM mt_orgs o
        JOIN mt_trials tr ON tr.org_id=o.id
        WHERE o.status='active' AND tr.status='active' AND tr.plan_code=?
          AND tr.starts_at_ms<=? AND tr.ends_at_ms>?
        ORDER BY id""",
        (plan_code, at_ms, at_ms, plan_code, at_ms, at_ms),
    ).fetchall()
    return [row["id"] for row in rows]


@router.post("/plans/{code}/grant-period-cards")
def grant_plan_period_cards(code: str, payload: PeriodGrantInput, request: Request,
                            identity: dict = Depends(require_roles(*WRITE_ROLES))):
    """给持有该计划的组织发放「本周期」重置卡；同一周期重复调用是幂等的。"""
    at = now_ms() if payload.at_ms is None else int(payload.at_ms)
    with database(request).transaction() as connection:
        plan = _plan_or_404(connection, code)
        org_ids = payload.org_ids or _plan_org_ids(connection, code, at)
        results = []
        total_cards = 0
        for org_id in org_ids[:5000]:
            result = rewards.grant_period_cards(
                connection, org_id=org_id, plan=plan, at_ms=at, dry_run=payload.dry_run,
            )
            total_cards += len(result["issued"]) + (result["count"] if payload.dry_run and not result["duplicate"] and not result["skipped"] else NON_NEGATIVE)
            results.append({
                "org_id": org_id, "period": result["period"], "period_key": result["period_key"],
                "interval": result.get("interval", DEFAULT_RESET_INTERVAL), "anchor_ms": result.get("anchor_ms"),
                "count": result["count"], "duplicate": result["duplicate"], "skipped": result["skipped"],
                "issued": len(result["issued"]),
            })
        if not payload.dry_run:
            write_audit(
                connection, org_id=None, actor_type="admin", actor_id=identity["admin_user_id"],
                action="reset_card.grant_period", object_type="plan", object_id=code,
                after={"period": results[0]["period"] if results else None,
                       "period_key": results[0]["period_key"] if results else None,
                       "orgs": len(results), "cards": total_cards},
            )
    return {
        "plan_code": code, "dry_run": payload.dry_run, "orgs": len(results),
        "cards": total_cards, "results": results,
        "period": results[0]["period"] if results else None,
        "period_key": results[0]["period_key"] if results else None,
    }


@router.post("/period-cards/run-due")
def run_due_period_cards(request: Request, at_ms: int | None = None,
                         identity: dict = Depends(require_roles(*WRITE_ROLES))):
    """扫描所有启用档位，给持有有效权益的组织发放「当前周期」重置卡。

    供定时任务调用（``server/scripts/run_tier_grants.py``）；同一周期重复执行
    由 ``plan-period:<code>:<period_key>`` 幂等，不会重复发卡。
    """
    at = now_ms() if at_ms is None else int(at_ms)
    plans_summary: list[dict] = []
    with database(request).transaction() as connection:
        plans = connection.execute(
            """SELECT * FROM mt_plans
            WHERE active=1 AND quota_period IS NOT NULL
              AND reset_card_period!='none' AND monthly_reset_cards>0
            ORDER BY code"""
        ).fetchall()
        for plan_index, plan in enumerate(plans):
            if str(plan["reset_card_period"] or "none") == "none":
                continue
            org_ids = _plan_org_ids(connection, plan["code"], at)
            issued = 0
            duplicates = 0
            failures = 0
            for index, org_id in enumerate(org_ids):
                savepoint = f"due_{plan_index}_{index}"
                connection.execute(f"SAVEPOINT {savepoint}")
                try:
                    result = rewards.grant_period_cards(connection, org_id=org_id, plan=plan, at_ms=at)
                    connection.execute(f"RELEASE SAVEPOINT {savepoint}")
                    issued += len(result["issued"])
                    duplicates += 1 if result["duplicate"] else 0
                except Exception:  # noqa: BLE001 - 单个组织异常不影响整轮
                    connection.execute(f"ROLLBACK TO SAVEPOINT {savepoint}")
                    connection.execute(f"RELEASE SAVEPOINT {savepoint}")
                    failures += 1
            plans_summary.append({
                "plan_code": plan["code"], "period": plan["reset_card_period"],
                "interval": int(plan["reset_card_interval"] or DEFAULT_RESET_INTERVAL),
                "orgs": len(org_ids), "cards": issued, "duplicates": duplicates,
                "failures": failures,
            })
        cards = sum(item["cards"] for item in plans_summary)
        if cards:
            write_audit(
                connection, org_id=None, actor_type="admin", actor_id=identity["admin_user_id"],
                action="reset_card.run_due", object_type="plan", object_id="*",
                after={"plans": plans_summary, "cards": cards},
            )
    return {"at_ms": at, "plans": plans_summary,
            "cards": sum(item["cards"] for item in plans_summary)}


def _segment_org_ids(connection, payload: "ResetCardBulkInput", at_ms: int) -> list[str]:
    clauses = []
    params: list[object] = []
    if payload.org_status != "any":
        clauses.append("o.status=?")
        params.append(payload.org_status)
    if payload.created_after_ms is not None:
        clauses.append("o.created_at_ms>=?")
        params.append(int(payload.created_after_ms))
    if payload.created_before_ms is not None:
        clauses.append("o.created_at_ms<=?")
        params.append(int(payload.created_before_ms))
    if payload.org_ids:
        clauses.append("o.id IN (" + ",".join("?" for _ in payload.org_ids) + ")")
        params.extend(payload.org_ids)
    if payload.member_count_min is not None or payload.member_count_max is not None:
        member_clause = "(SELECT COUNT(*) FROM mt_memberships m WHERE m.org_id=o.id)"
        if payload.member_count_min is not None:
            clauses.append(f"{member_clause}>=?")
            params.append(int(payload.member_count_min))
        if payload.member_count_max is not None:
            clauses.append(f"{member_clause}<=?")
            params.append(int(payload.member_count_max))
    sql = "SELECT DISTINCT o.id AS id FROM mt_orgs o"
    if payload.plan_codes:
        sql += (
            " JOIN mt_entitlements e ON e.org_id=o.id AND e.status='active'"
            " AND e.starts_at_ms<=? AND (e.ends_at_ms IS NULL OR e.ends_at_ms>?)"
        )
        params = [at_ms, at_ms] + params
        clauses.append("e.plan_code IN (" + ",".join("?" for _ in payload.plan_codes) + ")")
        params.extend(payload.plan_codes)
    if clauses:
        sql += " WHERE " + " AND ".join(clauses)
    sql += " ORDER BY o.id LIMIT ?"
    params.append(payload.limit_orgs)
    rows = connection.execute(sql, tuple(params)).fetchall()
    return [row["id"] for row in rows]


def _grant_view(row) -> dict:
    return {
        "batch_id": row["id"],
        "idempotency_key": row["idempotency_key"],
        "actor_id": row["actor_id"],
        "filters": json.loads(row["filter_json"] or "{}"),
        "count_per_org": int(row["count_per_org"]),
        "expires_at_ms": int(row["expires_at_ms"]) if row["expires_at_ms"] is not None else None,
        "reason": row["reason"],
        "status": row["status"],
        "total_orgs": int(row["total_orgs"]),
        "succeeded_orgs": int(row["succeeded_orgs"]),
        "failed_orgs": int(row["failed_orgs"]),
        "cards_issued": int(row["cards_issued"]),
        "last_error": row["last_error"],
        "created_at_ms": int(row["created_at_ms"]),
        "updated_at_ms": int(row["updated_at_ms"]),
        "completed_at_ms": int(row["completed_at_ms"]) if row["completed_at_ms"] is not None else None,
    }


def _issue_grant_item(connection, *, grant_id: str, org_id: str, count: int, reason: str,
                      actor: str, expires_at: int | None, at: int) -> tuple[list[dict], int, str]:
    """发放单个组织的卡；返回 (新明文卡, 本次张数, 状态)。

    历史批次重试时，若库里已有同一 ``source_id`` 的卡，视为已发放，
    不再生成第二批，也不把明文重新编造出来。
    """
    existing = connection.execute(
        "SELECT COUNT(*) AS n FROM mt_reset_cards WHERE org_id=? AND source_id=?",
        (org_id, grant_id),
    ).fetchone()
    if int(existing["n"] if existing is not None else 0) >= count:
        return [], count, "skipped"
    issued = rewards.issue_cards(
        connection, org_id=org_id, count=count,
        reason=reason, actor=actor, source="admin-bulk",
        source_id=grant_id, expires_at_ms=expires_at, at_ms=at,
    )
    return issued, len(issued), "issued"


def _run_grant_items(connection, *, grant, org_ids: list[str], actor: str, at: int) -> tuple[list[dict], int]:
    """逐组织发放，单个组织失败只回滚该组织的保存点，不拖垮整批。"""
    count = int(grant["count_per_org"])
    expires_at = int(grant["expires_at_ms"]) if grant["expires_at_ms"] is not None else None
    reason = grant["reason"] or "后台按群体发放"
    groups: list[dict] = []
    total_cards = 0
    for index, org_id in enumerate(org_ids):
        savepoint = f"bulk_item_{index}"
        connection.execute(f"SAVEPOINT {savepoint}")
        try:
            item = connection.execute(
                "SELECT * FROM mt_reset_card_grant_items WHERE grant_id=? AND org_id=?",
                (grant["id"], org_id),
            ).fetchone()
            if item is not None and item["status"] == "issued":
                connection.execute(f"RELEASE SAVEPOINT {savepoint}")
                continue
            issued, cards, status = _issue_grant_item(
                connection, grant_id=grant["id"], org_id=org_id, count=count,
                reason=reason, actor=actor, expires_at=expires_at, at=at,
            )
            attempts = int(item["attempts"] if item is not None else NON_NEGATIVE) + ATTEMPT_STEP
            connection.execute(
                """INSERT INTO mt_reset_card_grant_items
                (grant_id,org_id,status,attempts,cards_issued,error_code,error_message,updated_at_ms)
                VALUES(?,?,?,?,?,'','',?)
                ON CONFLICT(grant_id,org_id) DO UPDATE SET
                  status=excluded.status,attempts=excluded.attempts,
                  cards_issued=excluded.cards_issued,error_code='',error_message='',
                  updated_at_ms=excluded.updated_at_ms""",
                (grant["id"], org_id, status, attempts, cards, at),
            )
            connection.execute(f"RELEASE SAVEPOINT {savepoint}")
            if issued:
                total_cards += cards
                groups.append({"org_id": org_id, "cards": issued})
        except ApiError as exc:
            connection.execute(f"ROLLBACK TO SAVEPOINT {savepoint}")
            connection.execute(f"RELEASE SAVEPOINT {savepoint}")
            _record_grant_item_failure(connection, grant_id=grant["id"], org_id=org_id,
                                       code=exc.code, message=exc.message, at=at)
        except Exception as exc:  # noqa: BLE001 - 单个组织失败必须留痕并继续
            connection.execute(f"ROLLBACK TO SAVEPOINT {savepoint}")
            connection.execute(f"RELEASE SAVEPOINT {savepoint}")
            _record_grant_item_failure(connection, grant_id=grant["id"], org_id=org_id,
                                       code="GRANT_ITEM_FAILED", message=str(exc)[:500], at=at)
    return groups, total_cards


def _record_grant_item_failure(connection, *, grant_id: str, org_id: str, code: str,
                               message: str, at: int) -> None:
    row = connection.execute(
        "SELECT attempts FROM mt_reset_card_grant_items WHERE grant_id=? AND org_id=?",
        (grant_id, org_id),
    ).fetchone()
    attempts = int(row["attempts"] if row is not None else NON_NEGATIVE) + ATTEMPT_STEP
    connection.execute(
        """INSERT INTO mt_reset_card_grant_items
        (grant_id,org_id,status,attempts,cards_issued,error_code,error_message,updated_at_ms)
        VALUES(?,?,'failed',?,0,?,?,?)
        ON CONFLICT(grant_id,org_id) DO UPDATE SET
          status='failed',attempts=excluded.attempts,error_code=excluded.error_code,
          error_message=excluded.error_message,updated_at_ms=excluded.updated_at_ms""",
        (grant_id, org_id, attempts, code, message, at),
    )


def _refresh_grant_status(connection, grant_id: str, at: int) -> dict:
    counts = connection.execute(
        """SELECT
          SUM(CASE WHEN status='issued' THEN 1 ELSE 0 END) AS ok,
          SUM(CASE WHEN status='failed' THEN 1 ELSE 0 END) AS bad,
          COALESCE(SUM(cards_issued),0) AS cards,
          COUNT(*) AS total
        FROM mt_reset_card_grant_items WHERE grant_id=?""",
        (grant_id,),
    ).fetchone()
    ok = int(counts["ok"] or 0)
    bad = int(counts["bad"] or 0)
    total = int(counts["total"] or 0)
    cards = int(counts["cards"] or 0)
    if bad == 0:
        status = "completed"
    elif ok > 0:
        status = "partial"
    else:
        status = "failed"
    last_error = connection.execute(
        """SELECT error_code,error_message FROM mt_reset_card_grant_items
        WHERE grant_id=? AND status='failed' ORDER BY updated_at_ms DESC LIMIT 1""",
        (grant_id,),
    ).fetchone()
    connection.execute(
        """UPDATE mt_reset_card_grants SET status=?,total_orgs=?,succeeded_orgs=?,
        failed_orgs=?,cards_issued=?,last_error=?,updated_at_ms=?,completed_at_ms=? WHERE id=?""",
        (status, total, ok, bad, cards,
         f"{last_error['error_code']}: {last_error['error_message']}"[:500] if last_error else "",
         at, at, grant_id),
    )
    return {"status": status, "total_orgs": total, "succeeded_orgs": ok,
            "failed_orgs": bad, "cards_issued": cards}


@router.post("/reset-cards/bulk-grant")
def bulk_grant_reset_cards(payload: ResetCardBulkInput, request: Request,
                           identity: dict = Depends(require_roles(*WRITE_ROLES))):
    """按用户群体一键发放重置卡：先 dry_run 预览命中组织，再真实发放。

    明文口令只在发放响应的这一次返回；库里只保存摘要与尾号。
    批次与逐组织项目落表，失败项目可单独重试，重复提交由幂等键收敛。
    """
    if (payload.member_count_min is not None and payload.member_count_max is not None
            and payload.member_count_max < payload.member_count_min):
        raise ApiError(422, "SEGMENT_INVALID", "成员数上限不能小于下限")
    at = now_ms()
    expires_at = None
    if payload.expires_in_days is not None:
        expires_at = at + payload.expires_in_days * 86_400_000
    filters = payload.model_dump(exclude={"dry_run", "count", "reason", "expires_in_days",
                                          "limit_orgs", "idempotency_key"})
    with database(request).transaction() as connection:
        if not payload.dry_run and payload.idempotency_key:
            existing = connection.execute(
                "SELECT * FROM mt_reset_card_grants WHERE idempotency_key=?",
                (payload.idempotency_key,),
            ).fetchone()
            if existing is not None:
                return {"dry_run": False, "duplicate": True, "batch_id": existing["id"],
                        "orgs": int(existing["succeeded_orgs"]), "cards": int(existing["cards_issued"]),
                        "groups": [], "grant": _grant_view(existing),
                        "message": "幂等键命中：本次未重复发卡"}
        org_ids = _segment_org_ids(connection, payload, at)
        truncated = len(org_ids) >= payload.limit_orgs
        if payload.dry_run:
            return {"dry_run": True, "duplicate": False, "orgs": len(org_ids),
                    "cards": len(org_ids) * payload.count, "org_ids": org_ids[:500],
                    "truncated": truncated, "batch_id": None}
        batch_id = f"bulk-{new_id()}"
        connection.execute("SAVEPOINT bulk_create")
        try:
            connection.execute(
                """INSERT INTO mt_reset_card_grants
                (id,idempotency_key,actor_id,filter_json,count_per_org,expires_at_ms,reason,status,
                 total_orgs,succeeded_orgs,failed_orgs,cards_issued,last_error,
                 created_at_ms,updated_at_ms,completed_at_ms)
                VALUES(?,?,?,?,?,?,?,'running',0,0,0,0,'',?,?,NULL)""",
                (batch_id, payload.idempotency_key or None, identity["admin_user_id"],
                 json.dumps(filters, ensure_ascii=False), payload.count, expires_at,
                 payload.reason[:REASON_MAX_CHARS], at, at),
            )
            connection.execute("RELEASE SAVEPOINT bulk_create")
        except Exception as exc:  # noqa: BLE001 - 并发同键时回读既有批次
            connection.execute("ROLLBACK TO SAVEPOINT bulk_create")
            connection.execute("RELEASE SAVEPOINT bulk_create")
            existing = connection.execute(
                "SELECT * FROM mt_reset_card_grants WHERE idempotency_key=?",
                (payload.idempotency_key or "",),
            ).fetchone()
            if existing is None:
                raise
            return {"dry_run": False, "duplicate": True, "batch_id": existing["id"],
                    "orgs": int(existing["succeeded_orgs"]), "cards": int(existing["cards_issued"]),
                    "groups": [], "grant": _grant_view(existing),
                    "message": f"幂等键已存在，未重复发卡（{type(exc).__name__}）"}
        for org_id in org_ids:
            connection.execute(
                """INSERT INTO mt_reset_card_grant_items
                (grant_id,org_id,status,attempts,cards_issued,error_code,error_message,updated_at_ms)
                VALUES(?,?,'pending',0,0,'','',?) ON CONFLICT(grant_id,org_id) DO NOTHING""",
                (batch_id, org_id, at),
            )
        grant = connection.execute(
            "SELECT * FROM mt_reset_card_grants WHERE id=?", (batch_id,)
        ).fetchone()
        groups, total = _run_grant_items(
            connection, grant=grant, org_ids=org_ids,
            actor=identity["admin_user_id"], at=at,
        )
        summary = _refresh_grant_status(connection, batch_id, at)
        write_audit(
            connection, org_id=None, actor_type="admin", actor_id=identity["admin_user_id"],
            action="reset_card.bulk_grant", object_type="reset_card_batch", object_id=batch_id,
            after={"orgs": summary["succeeded_orgs"], "cards": total,
                   "failed_orgs": summary["failed_orgs"], "status": summary["status"],
                   "count_per_org": payload.count, "reason": payload.reason[:REASON_MAX_CHARS],
                   "plan_codes": payload.plan_codes, "org_status": payload.org_status,
                   "expires_at_ms": expires_at, "idempotency_key": payload.idempotency_key},
        )
        grant = connection.execute(
            "SELECT * FROM mt_reset_card_grants WHERE id=?", (batch_id,)
        ).fetchone()
    return {
        "dry_run": False, "duplicate": False, "batch_id": batch_id,
        "orgs": summary["succeeded_orgs"], "cards": total, "groups": groups,
        "failed_orgs": summary["failed_orgs"], "status": summary["status"],
        "truncated": truncated, "grant": _grant_view(grant),
    }


@router.get("/reset-cards/grants")
def list_reset_card_grants(request: Request, status: str = "",
                           limit: int = Query(default=DEFAULT_PAGE_LIMIT, ge=POSITIVE, le=PAGE_LIMIT_MAX),
                           _: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).connection() as connection:
        if status:
            rows = connection.execute(
                "SELECT * FROM mt_reset_card_grants WHERE status=? ORDER BY created_at_ms DESC,id DESC LIMIT ?",
                (status, limit),
            ).fetchall()
        else:
            rows = connection.execute(
                "SELECT * FROM mt_reset_card_grants ORDER BY created_at_ms DESC,id DESC LIMIT ?",
                (limit,),
            ).fetchall()
    return [_grant_view(row) for row in rows]


@router.get("/reset-cards/grants/{batch_id}")
def get_reset_card_grant(batch_id: str, request: Request,
                         _: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).connection() as connection:
        grant = connection.execute(
            "SELECT * FROM mt_reset_card_grants WHERE id=?", (batch_id,)
        ).fetchone()
        if grant is None:
            raise ApiError(404, "GRANT_NOT_FOUND", "发卡批次不存在")
        items = connection.execute(
            """SELECT org_id,status,attempts,cards_issued,error_code,error_message,updated_at_ms
            FROM mt_reset_card_grant_items WHERE grant_id=? ORDER BY org_id""",
            (batch_id,),
        ).fetchall()
    return {**_grant_view(grant), "items": [dict(row) for row in items]}


@router.post("/reset-cards/grants/{batch_id}/retry")
def retry_reset_card_grant(batch_id: str, request: Request,
                           identity: dict = Depends(require_roles(*WRITE_ROLES))):
    """只重试失败/未完成的组织；已成功项目跳过，不会二次发卡。"""
    at = now_ms()
    with database(request).transaction() as connection:
        grant = connection.execute(
            "SELECT * FROM mt_reset_card_grants WHERE id=?", (batch_id,)
        ).fetchone()
        if grant is None:
            raise ApiError(404, "GRANT_NOT_FOUND", "发卡批次不存在")
        rows = connection.execute(
            """SELECT org_id FROM mt_reset_card_grant_items
            WHERE grant_id=? AND status IN ('failed','pending') ORDER BY org_id""",
            (batch_id,),
        ).fetchall()
        org_ids = [row["org_id"] for row in rows]
        if not org_ids:
            return {"batch_id": batch_id, "retried_orgs": NON_NEGATIVE, "groups": [], "cards": NON_NEGATIVE,
                    "status": grant["status"], "message": "没有失败或待处理的组织"}
        groups, total = _run_grant_items(
            connection, grant=grant, org_ids=org_ids,
            actor=identity["admin_user_id"], at=at,
        )
        summary = _refresh_grant_status(connection, batch_id, at)
        write_audit(
            connection, org_id=None, actor_type="admin", actor_id=identity["admin_user_id"],
            action="reset_card.bulk_grant.retry", object_type="reset_card_batch", object_id=batch_id,
            after={"retried_orgs": len(org_ids), "cards": total, "status": summary["status"]},
        )
    return {"batch_id": batch_id, "retried_orgs": len(org_ids), "groups": groups,
            "cards": total, "status": summary["status"], **summary}


def _bonus_view(row, redeemed_count: int | None = None) -> dict:
    result = {
        "id": row["id"], "name": row["name"], "min_amount_minor": int(row["min_amount_minor"]),
        "bonus_stars": int(row["bonus_stars"]), "bonus_cards": int(row["bonus_cards"]),
        "starts_at_ms": int(row["starts_at_ms"]), "ends_at_ms": int(row["ends_at_ms"]),
        "active": bool(row["active"]), "priority": int(row["priority"]), "note": row["note"],
        "stackable": bool(row["stackable"]) if "stackable" in row.keys() else False,
        "per_user_limit": int(row["per_user_limit"]) if "per_user_limit" in row.keys() else NON_NEGATIVE,
        "created_at_ms": int(row["created_at_ms"]), "updated_at_ms": int(row["updated_at_ms"]),
    }
    if redeemed_count is not None:
        result["redeemed_count"] = int(redeemed_count)
    return result


@router.get("/recharge-bonuses")
def list_recharge_bonuses(request: Request, _: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).connection() as connection:
        rows = connection.execute(
            """SELECT b.*,
            (SELECT COUNT(*) FROM mt_recharge_bonus_redemptions r WHERE r.bonus_id=b.id) AS redeemed_count
            FROM mt_recharge_bonuses b
            ORDER BY b.priority DESC, b.min_amount_minor ASC, b.id"""
        ).fetchall()
    return [_bonus_view(row, row["redeemed_count"]) for row in rows]


def _validate_bonus_window(payload: RechargeBonusInput) -> None:
    if payload.ends_at_ms <= payload.starts_at_ms:
        raise ApiError(422, "BONUS_WINDOW_INVALID", "结束时间必须晚于开始时间")
    if payload.bonus_stars <= 0 and payload.bonus_cards <= 0:
        raise ApiError(422, "BONUS_EMPTY", "赠送星辰与重置卡不能同时为 0")


@router.post("/recharge-bonuses", status_code=201)
def create_recharge_bonus(payload: RechargeBonusInput, request: Request,
                          identity: dict = Depends(require_roles(*WRITE_ROLES))):
    _validate_bonus_window(payload)
    at = now_ms()
    bonus_id = new_id()
    with database(request).transaction() as connection:
        connection.execute(
            """INSERT INTO mt_recharge_bonuses
            (id,name,min_amount_minor,bonus_stars,bonus_cards,starts_at_ms,ends_at_ms,
             active,priority,note,stackable,per_user_limit,created_at_ms,updated_at_ms)
            VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?)""",
            (bonus_id, payload.name, payload.min_amount_minor, payload.bonus_stars,
             payload.bonus_cards, payload.starts_at_ms, payload.ends_at_ms,
             SQL_TRUE if payload.active else SQL_FALSE, payload.priority, payload.note[:NOTE_MAX_CHARS],
             SQL_TRUE if payload.stackable else SQL_FALSE, payload.per_user_limit, at, at),
        )
        row = connection.execute("SELECT * FROM mt_recharge_bonuses WHERE id=?", (bonus_id,)).fetchone()
        write_audit(connection, org_id=None, actor_type="admin", actor_id=identity["admin_user_id"],
                    action="recharge_bonus.create", object_type="recharge_bonus", object_id=bonus_id,
                    after=_bonus_view(row))
    return _bonus_view(row)


@router.put("/recharge-bonuses/{bonus_id}")
def update_recharge_bonus(bonus_id: str, payload: RechargeBonusInput, request: Request,
                          identity: dict = Depends(require_roles(*WRITE_ROLES))):
    _validate_bonus_window(payload)
    with database(request).transaction() as connection:
        before = connection.execute(
            "SELECT * FROM mt_recharge_bonuses WHERE id=?", (bonus_id,)
        ).fetchone()
        if before is None:
            raise ApiError(404, "BONUS_NOT_FOUND", "充值送规则不存在")
        connection.execute(
            """UPDATE mt_recharge_bonuses SET name=?,min_amount_minor=?,bonus_stars=?,bonus_cards=?,
            starts_at_ms=?,ends_at_ms=?,active=?,priority=?,note=?,stackable=?,per_user_limit=?,
            updated_at_ms=? WHERE id=?""",
            (payload.name, payload.min_amount_minor, payload.bonus_stars, payload.bonus_cards,
             payload.starts_at_ms, payload.ends_at_ms, 1 if payload.active else 0,
             payload.priority, payload.note[:500], 1 if payload.stackable else 0,
             payload.per_user_limit, now_ms(), bonus_id),
        )
        row = connection.execute("SELECT * FROM mt_recharge_bonuses WHERE id=?", (bonus_id,)).fetchone()
        write_audit(connection, org_id=None, actor_type="admin", actor_id=identity["admin_user_id"],
                    action="recharge_bonus.update", object_type="recharge_bonus", object_id=bonus_id,
                    before=_bonus_view(before), after=_bonus_view(row))
    return _bonus_view(row)


class BonusActiveInput(BaseModel):
    active: bool


@router.post("/recharge-bonuses/{bonus_id}/active")
def set_recharge_bonus_active(bonus_id: str, payload: BonusActiveInput, request: Request,
                              identity: dict = Depends(require_roles(*WRITE_ROLES))):
    """活动上下线：只改 active，不重建规则，已产生的兑换记录保持可查。"""
    with database(request).transaction() as connection:
        before = connection.execute(
            "SELECT * FROM mt_recharge_bonuses WHERE id=?", (bonus_id,)
        ).fetchone()
        if before is None:
            raise ApiError(404, "BONUS_NOT_FOUND", "充值送规则不存在")
        connection.execute(
            "UPDATE mt_recharge_bonuses SET active=?,updated_at_ms=? WHERE id=?",
            (1 if payload.active else 0, now_ms(), bonus_id),
        )
        row = connection.execute("SELECT * FROM mt_recharge_bonuses WHERE id=?", (bonus_id,)).fetchone()
        _check(bool(row["active"]) == payload.active, "BONUS_ACTIVE_READBACK", "上下线状态回读不一致")
        write_audit(connection, org_id=None, actor_type="admin", actor_id=identity["admin_user_id"],
                    action="recharge_bonus.active" if payload.active else "recharge_bonus.inactive",
                    object_type="recharge_bonus", object_id=bonus_id,
                    before={"active": bool(before["active"])}, after={"active": bool(row["active"])})
    return _bonus_view(row)


@router.get("/recharge-bonuses/{bonus_id}/redemptions")
def list_recharge_bonus_redemptions(bonus_id: str, request: Request,
                                    limit: int = Query(default=DEFAULT_REDEMPTIONS_LIMIT, ge=POSITIVE, le=REDEMPTIONS_LIMIT_MAX),
                                    _: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).connection() as connection:
        if connection.execute("SELECT 1 FROM mt_recharge_bonuses WHERE id=?", (bonus_id,)).fetchone() is None:
            raise ApiError(404, "BONUS_NOT_FOUND", "充值送规则不存在")
        rows = connection.execute(
            """SELECT id,bonus_id,org_id,user_id,amount_minor,bonus_stars,bonus_cards,source_id,created_at_ms
            FROM mt_recharge_bonus_redemptions WHERE bonus_id=?
            ORDER BY created_at_ms DESC,id DESC LIMIT ?""",
            (bonus_id, limit),
        ).fetchall()
    return [dict(row) for row in rows]


@router.delete("/recharge-bonuses/{bonus_id}")
def delete_recharge_bonus(bonus_id: str, request: Request,
                          identity: dict = Depends(require_roles(*WRITE_ROLES))):
    with database(request).transaction() as connection:
        before = connection.execute(
            "SELECT * FROM mt_recharge_bonuses WHERE id=?", (bonus_id,)
        ).fetchone()
        if before is None:
            raise ApiError(404, "BONUS_NOT_FOUND", "充值送规则不存在")
        redeemed = int(connection.execute(
            "SELECT COUNT(*) AS n FROM mt_recharge_bonus_redemptions WHERE bonus_id=?", (bonus_id,),
        ).fetchone()["n"])
        if redeemed > 0:
            raise ApiError(409, "BONUS_HAS_REDEMPTIONS",
                           f"该规则已有 {redeemed} 条发放记录；请改用「下线」，不要删除历史事实")
        connection.execute("DELETE FROM mt_recharge_bonuses WHERE id=?", (bonus_id,))
        write_audit(connection, org_id=None, actor_type="admin", actor_id=identity["admin_user_id"],
                    action="recharge_bonus.delete", object_type="recharge_bonus", object_id=bonus_id,
                    before=_bonus_view(before))
    return {"deleted": bonus_id}
