from __future__ import annotations

from contextlib import closing
from datetime import datetime, timedelta, timezone
import hashlib
import re
import sqlite3
import uuid

from fastapi import APIRouter, Depends, Request
from fastapi.security import HTTPAuthorizationCredentials, HTTPBearer
from pydantic import BaseModel, Field, field_validator, model_validator

from .audit import write_audit
from .auth import hash_password, require_roles, verify_password
from .db import connect
from . import buyer_identity
from .desktop_license import (
    heartbeat as heartbeat_device,
    poll as poll_device,
    start as start_device,
    sync_bridge_license,
)
from .errors import ApiError
from .license_service import issue_response, models_catalog as build_models_catalog, new_access_token
from .billing import accounts, tier_gate
from .multitenant.base_url import public_base_url
from .multitenant.db import Database
from .multitenant.payments import PaymentService
from .tier_public import public_tiers

router = APIRouter()
bearer = HTTPBearer(auto_error=False)
TZ_UTC_8 = timezone(timedelta(hours=8))
EMAIL_RE = re.compile(r"^[^@\s]+@[^@\s]+\.[^@\s]+$")


def timestamp(value: datetime | None = None) -> str:
    return (value or datetime.now(TZ_UTC_8)).isoformat(timespec="seconds")


def normalized_email(value: str) -> str:
    value = value.strip().lower()
    if not EMAIL_RE.fullmatch(value):
        raise ValueError("邮箱无效")
    return value


class _IdentityConnection:
    """事务内代理：`executescript` 置空。

    sqlite3 的 `executescript` 会先隐式提交挂起事务；激活流程的建表因此放在
    `BEGIN IMMEDIATE` 之前（`_ensure_buyer_identity`），事务内只执行普通 SQL。
    """

    def __init__(self, connection: sqlite3.Connection) -> None:
        self._connection = connection

    def execute(self, sql: str, params=()):
        return self._connection.execute(sql, params)

    def executescript(self, script: str) -> None:
        return None


def _ensure_buyer_identity(connection: sqlite3.Connection) -> None:
    """调用点必须在 BEGIN 之前：建表语句自带隐式提交，不能放进业务事务。"""
    buyer_identity.ensure_schema(connection)


def _site_user_email(connection: sqlite3.Connection, mt_user_id: str) -> str | None:
    """站点账号的规范化邮箱；`mt_users` 不存在时返回 None（当前库无多租户层，无法校验）。"""
    try:
        row = connection.execute("SELECT email FROM mt_users WHERE id=?", (mt_user_id,)).fetchone()
    except sqlite3.OperationalError as exc:
        if "no such table" in str(exc).lower():
            return None
        raise
    return buyer_identity.normalize_email(row["email"]) if row is not None else ""


def _check_identity_binding(connection: sqlite3.Connection, email: str, license_user_id: str):
    """跨邮箱激活 fail-closed：身份行 / 授权行指向的站点账号必须同邮箱。

    过去「知道邮箱就能激活」的根因是授权账号与站点账号没有关联，也没有任何
    一致性校验。这里以规范化邮箱为唯一判据：一旦发现绑定指向另一个邮箱的
    站点账号、或同一站点账号已绑定别的授权账号，一律 403，而不是继续传播错误绑定。
    """
    normalized = buyer_identity.normalize_email(email)
    identity = buyer_identity.resolve(_IdentityConnection(connection), normalized)
    license_row = connection.execute(
        "SELECT mt_user_id, mt_org_id FROM license_users WHERE id=?", (license_user_id,)
    ).fetchone()
    bound_mt_users: set[str] = set()
    if identity is not None:
        if identity["license_user_id"] and identity["license_user_id"] != license_user_id:
            raise ApiError(403, "IDENTITY_EMAIL_MISMATCH", "该邮箱已关联另一个授权账号，禁止跨账号激活")
        if identity["mt_user_id"]:
            bound_mt_users.add(str(identity["mt_user_id"]))
    if license_row is not None and license_row["mt_user_id"]:
        bound_mt_users.add(str(license_row["mt_user_id"]))
    for mt_user_id in bound_mt_users:
        site_email = _site_user_email(connection, mt_user_id)
        if site_email is None:
            continue
        if site_email != normalized:
            raise ApiError(403, "IDENTITY_EMAIL_MISMATCH", "该授权邮箱与已绑定的站点账号邮箱不一致，禁止跨邮箱激活")
        other = connection.execute(
            "SELECT id FROM license_users WHERE mt_user_id=? AND id<>?", (mt_user_id, license_user_id),
        ).fetchone()
        if other is not None:
            raise ApiError(403, "IDENTITY_EMAIL_MISMATCH", "该站点账号已绑定另一个授权账号，禁止跨账号激活")
    return identity, license_row


def _link_license_identity(connection: sqlite3.Connection, email: str, license_user_id: str) -> None:
    """激活/建号成功后把 license_user_id 写进 buyer_identity，并双向回填 mt 指纹。"""
    normalized = buyer_identity.normalize_email(email)
    identity, license_row = _check_identity_binding(connection, normalized, license_user_id)
    mt_user_id = str(license_row["mt_user_id"]) if license_row is not None and license_row["mt_user_id"] else None
    mt_org_id = str(license_row["mt_org_id"]) if license_row is not None and license_row["mt_org_id"] else None
    if identity is not None:
        mt_user_id = identity["mt_user_id"] or mt_user_id
        mt_org_id = identity["mt_org_id"] or mt_org_id
    row = buyer_identity.upsert(
        _IdentityConnection(connection), normalized,
        mt_user_id=mt_user_id, mt_org_id=mt_org_id, license_user_id=license_user_id,
    )
    if row["mt_user_id"] and (license_row is None or not license_row["mt_user_id"]):
        connection.execute(
            "UPDATE license_users SET mt_user_id=?,mt_org_id=? WHERE id=?",
            (row["mt_user_id"], row["mt_org_id"], license_user_id),
        )


class ActivationInput(BaseModel):
    email: str
    invite_code: str | None = Field(default=None, min_length=1, max_length=200)
    password: str | None = Field(default=None, min_length=1, max_length=300)

    @field_validator("email")
    @classmethod
    def valid_email(cls, value: str) -> str:
        return normalized_email(value)

    @model_validator(mode="after")
    def one_credential(self):
        if bool(self.invite_code) == bool(self.password):
            raise ValueError("invite_code 与 password 必须且只能提供一项")
        return self


class UserCreateInput(BaseModel):
    email: str
    password: str = Field(min_length=8, max_length=300)
    tier_id: str = Field(min_length=1, max_length=128)

    @field_validator("email")
    @classmethod
    def valid_email(cls, value: str) -> str:
        return normalized_email(value)


class LicenseTierInput(BaseModel):
    tier_id: str = Field(min_length=1, max_length=128)


class DeviceStartInput(BaseModel):
    client_name: str = Field(default="Marguerite Desktop", min_length=1, max_length=200)


class DevicePollInput(BaseModel):
    device_code: str = Field(min_length=20, max_length=500)


class DeviceHeartbeatInput(BaseModel):
    client_name: str | None = Field(default=None, max_length=200)


class DesktopOrderInput(BaseModel):
    """桌面端只开放余额结算；微信支付等第三方通道后续接入。"""

    plan_code: str = Field(min_length=1, max_length=128)
    idempotency_key: str = Field(min_length=8, max_length=200)
    method: str = Field(default="balance", pattern="^balance$")


def user_dict(row: sqlite3.Row) -> dict:
    return {
        "id": row["id"],
        "email": row["email"],
        "created_at": row["created_at"],
        "disabled_at": row["disabled_at"],
        "license_id": row["license_id"],
        "tier_id": row["tier_id"],
        "license_status": row["license_status"],
        "activated_at": row["activated_at"],
        "revoked_at": row["revoked_at"],
    }


def _database(request: Request) -> Database:
    db = getattr(request.app.state, "gateway_db", None)
    return db if db is not None else Database(request.app.state.settings.database_url)


def _token_identity(connection: sqlite3.Connection, supplied: str) -> dict:
    token_id = hashlib.sha256(supplied.encode("utf-8")).hexdigest()
    row = connection.execute(
        """SELECT t.id AS token_id, lu.id AS license_user_id, lu.mt_user_id,
                  COALESCE(d.org_id,lu.mt_org_id) AS mt_org_id, d.id AS device_id,
                  lu.email, l.tier_id, l.status AS license_status, l.source
           FROM activation_tokens t
           JOIN license_users lu ON lu.id=t.user_id
           JOIN licenses l ON l.user_id=lu.id
           LEFT JOIN desktop_devices d ON d.activation_token_id=t.id
           WHERE t.id=? AND t.revoked_at IS NULL AND lu.disabled_at IS NULL
             AND (d.id IS NULL OR (d.revoked_at_ms IS NULL AND d.user_id=lu.mt_user_id
                  AND d.license_user_id=lu.id))""",
        (token_id,),
    ).fetchone()
    if row is None:
        raise ApiError(401, "UNAUTHORIZED", "access token 无效或已吊销")
    if row["license_status"] != "active":
        raise ApiError(409, "LICENSE_REVOKED", "授权已吊销")
    identity = dict(row)
    if row["mt_user_id"] and row["mt_org_id"]:
        member = connection.execute(
            "SELECT u.display_name FROM mt_memberships m JOIN mt_users u ON u.id=m.user_id "
            "WHERE m.user_id=? AND m.org_id=? AND u.status='active'",
            (row["mt_user_id"], row["mt_org_id"]),
        ).fetchone()
        if member is None:
            raise ApiError(403, "ORG_MEMBERSHIP_REQUIRED", "当前账号无法使用该组织")
        identity["display_name"] = member["display_name"]
        if row["source"] == "account":
            identity["tier_id"] = tier_gate.resolve_org_tier(connection, row["mt_org_id"])["id"]
    return identity


def _desktop_identity(connection: sqlite3.Connection, supplied: str) -> dict:
    row = _token_identity(connection, supplied)
    if not row["mt_user_id"] or not row["mt_org_id"]:
        raise ApiError(409, "ACCOUNT_NOT_LINKED", "该设备授权尚未绑定站点账号，请在账户中心完成桌面开通")
    return row


def _desktop_plan_view(tier: dict) -> dict:
    return {
        "code": tier["plan_code"],
        "name": tier["name"],
        "price_minor": int(round(float(tier["price"]) * 100)),
        "currency": tier["currency"],
        "token_quota": tier["token_quota"],
        "rpm": tier["rpm"],
        "max_concurrency": tier["max_concurrency"],
        "key_limit": tier["key_limit"],
        "allowed_models": tier["allowed_models"],
        "features": tier["features"],
        "badge": tier.get("badge"),
        "highlight": bool(tier.get("highlight")),
    }


def _desktop_store(connection: sqlite3.Connection, identity: sqlite3.Row) -> dict:
    all_tiers = public_tiers(connection)
    plans = [_desktop_plan_view(tier) for tier in all_tiers if tier.get("purchase_enabled")]
    org_id = identity["mt_org_id"]
    accounts.ensure_org_account(connection, org_id)
    balance = accounts.balance_of(connection, org_id)
    current = tier_gate.resolve_org_tier(connection, org_id)
    return {
        "plans": plans,
        "balance": {
            "available_minor": int(balance["available_minor"]),
            "currency": str(balance.get("currency") or "CNY"),
        },
        "current": {
            "tier_id": current["id"],
            "name": current["name"],
            "plan_code": current.get("plan", {}).get("code"),
        },
        "methods": [
            {"id": "balance", "label": "账户余额", "enabled": True},
            {"id": "wechat", "label": "微信支付", "enabled": False, "reason": "后续接入"},
        ],
    }


def active_tier(connection: sqlite3.Connection, tier_id: str) -> sqlite3.Row:
    row = connection.execute(
        "SELECT t.*, r.revoked_at AS tier_revoked_at FROM license_tiers t "
        "LEFT JOIN license_tier_revocations r ON r.tier_id=t.id WHERE t.id=?",
        (tier_id,),
    ).fetchone()
    if row is None:
        raise ApiError(404, "LICENSE_TIER_NOT_FOUND", "授权档位不存在")
    if row["tier_revoked_at"]:
        raise ApiError(409, "LICENSE_TIER_REVOKED", "授权档位已吊销")
    return row


@router.post("/api/license/activate", status_code=201)
def activate(payload: ActivationInput, request: Request):
    settings = request.app.state.settings
    with closing(connect(settings.database_url)) as connection:
        _ensure_buyer_identity(connection)
        connection.execute("BEGIN IMMEDIATE")
        if payload.invite_code:
            invite = connection.execute(
                "SELECT i.*, COALESCE(g.tier_id, 'personal_noncommercial') AS grant_tier_id, "
                "r.revoked_at AS tier_revoked_at FROM invites i "
                "LEFT JOIN invite_grants g ON g.code=i.code "
                "LEFT JOIN license_tier_revocations r ON r.tier_id=COALESCE(g.tier_id, 'personal_noncommercial') "
                "WHERE i.code=?",
                (payload.invite_code,),
            ).fetchone()
            if invite is None:
                raise ApiError(404, "INVITE_NOT_FOUND", "邀请码不存在")
            if invite["revoked_at"]:
                raise ApiError(409, "INVITE_REVOKED", "邀请码已吊销")
            if invite["used_at"]:
                raise ApiError(409, "INVITE_ALREADY_USED", "邀请码已使用")
            if invite["email"].lower() != payload.email:
                raise ApiError(422, "INVITE_EMAIL_MISMATCH", "邀请码与邮箱不匹配")
            if datetime.fromisoformat(invite["expires_at"]) < datetime.now(TZ_UTC_8):
                raise ApiError(410, "INVITE_EXPIRED", "邀请码已过期")
            if invite["tier_revoked_at"]:
                raise ApiError(409, "LICENSE_TIER_REVOKED", "授权档位已吊销")
            tier_id = invite["grant_tier_id"]
            user = connection.execute("SELECT * FROM license_users WHERE email=? COLLATE NOCASE", (payload.email,)).fetchone()
            if user is None:
                user_id = uuid.uuid4().hex
                connection.execute(
                    "INSERT INTO license_users (id, email, password_hash, created_at) VALUES (?, ?, NULL, ?)",
                    (user_id, payload.email, timestamp()),
                )
            else:
                user_id = user["id"]
                if user["disabled_at"]:
                    raise ApiError(409, "LICENSE_USER_DISABLED", "授权账号已停用")
                existing = connection.execute("SELECT status FROM licenses WHERE user_id=?", (user_id,)).fetchone()
                if existing:
                    if existing["status"] != "active":
                        raise ApiError(409, "LICENSE_REVOKED", "授权已吊销")
                    raise ApiError(409, "LICENSE_ALREADY_ACTIVE", "账号已有有效授权")
            license_id = uuid.uuid4().hex
            connection.execute(
                "INSERT INTO licenses (id, user_id, tier_id, activated_at) VALUES (?, ?, ?, ?)",
                (license_id, user_id, tier_id, timestamp()),
            )
            connection.execute("UPDATE invites SET used_at=? WHERE code=?", (timestamp(), payload.invite_code))
            _link_license_identity(connection, payload.email, user_id)
        else:
            user = connection.execute("SELECT * FROM license_users WHERE email=? COLLATE NOCASE", (payload.email,)).fetchone()
            if user is None or user["disabled_at"] or not user["password_hash"] or not verify_password(payload.password or "", user["password_hash"]):
                raise ApiError(401, "UNAUTHORIZED", "授权账号或口令错误")
            user_id = user["id"]
            license_row = connection.execute("SELECT * FROM licenses WHERE user_id=?", (user_id,)).fetchone()
            if license_row is None:
                raise ApiError(404, "LICENSE_NOT_FOUND", "账号尚未分配授权")
            if license_row["status"] != "active":
                raise ApiError(409, "LICENSE_REVOKED", "授权已吊销")
            active_tier(connection, license_row["tier_id"])
            tier_id = license_row["tier_id"]
            _link_license_identity(connection, payload.email, user_id)
        access_token = new_access_token(connection, user_id)
        write_audit(connection, request, "license.activate", user_id, "activated", {"tier_id": tier_id})
        result = issue_response(settings, connection, user_id, access_token)
        connection.commit()
    return result


@router.post("/api/license/device/start")
def device_start(payload: DeviceStartInput, request: Request):
    return start_device(
        _database(request),
        base_url=public_base_url(request, request.app.state.settings),
        client_name=payload.client_name,
        client_ip=request.client.host if request.client else "",
    )


@router.post("/api/license/device/poll")
def device_poll(payload: DevicePollInput, request: Request):
    return poll_device(_database(request), request.app.state.settings, device_code=payload.device_code)


@router.post("/api/license/desktop/heartbeat")
def desktop_heartbeat(
    payload: DeviceHeartbeatInput,
    request: Request,
    credentials: HTTPAuthorizationCredentials | None = Depends(bearer),
):
    supplied = credentials.credentials if credentials and credentials.scheme.lower() == "bearer" else ""
    if not supplied:
        raise ApiError(401, "UNAUTHORIZED", "需要设备登录返回的 Bearer access token")
    return heartbeat_device(
        _database(request),
        access_token=supplied,
        client_name=payload.client_name,
    )


@router.get("/api/license/entitlement")
def entitlement(request: Request, credentials: HTTPAuthorizationCredentials | None = Depends(bearer)):
    supplied = credentials.credentials if credentials and credentials.scheme.lower() == "bearer" else ""
    if not supplied:
        raise ApiError(401, "UNAUTHORIZED", "需要激活接口返回的 Bearer access token")
    with closing(connect(request.app.state.settings.database_url)) as connection:
        row = _token_identity(connection, supplied)
        return issue_response(request.app.state.settings, connection, row["license_user_id"], tier_id=row["tier_id"])


@router.get("/api/license/desktop/purchases")
def desktop_purchases(request: Request, credentials: HTTPAuthorizationCredentials | None = Depends(bearer)):
    """桌面端拉取已购生态商品（activation Bearer，无需再登录一次）。

    与 /api/eco/desktop/sync 同一份数据源，只是鉴权走设备令牌：
    license_users.mt_user_id → mt 账号 → 生态权益与 install_queue。
    """
    supplied = credentials.credentials if credentials and credentials.scheme.lower() == "bearer" else ""
    if not supplied:
        raise ApiError(401, "UNAUTHORIZED", "需要激活接口返回的 Bearer access token")
    with closing(connect(request.app.state.settings.database_url)) as connection:
        row = connection.execute(
            """SELECT mu.id AS mt_user_id,mu.email,mu.display_name FROM activation_tokens t
               JOIN license_users lu ON lu.id=t.user_id
               JOIN mt_users mu ON mu.id=lu.mt_user_id AND mu.status='active'
               WHERE t.id=? AND t.revoked_at IS NULL AND lu.disabled_at IS NULL""",
            (hashlib.sha256(supplied.encode("utf-8")).hexdigest(),),
        ).fetchone()
        if row is None:
            raise ApiError(409, "ACCOUNT_NOT_LINKED", "该设备授权尚未绑定站点账号，请在账户中心完成桌面开通")
        identity = {"user": {
            "id": row["mt_user_id"], "email": row["email"],
            "display_name": row["display_name"] or "",
        }}
        from .ecosystem import service as eco_service  # 延迟导入，避免授权模块反向依赖生态
        data = eco_service.desktop_sync(connection, request.app.state.settings, identity)
        connection.commit()
        return data


@router.get("/api/license/desktop/store")
def desktop_store(request: Request, credentials: HTTPAuthorizationCredentials | None = Depends(bearer)):
    supplied = credentials.credentials if credentials and credentials.scheme.lower() == "bearer" else ""
    if not supplied:
        raise ApiError(401, "UNAUTHORIZED", "需要激活接口返回的 Bearer access token")
    with closing(connect(request.app.state.settings.database_url)) as connection:
        identity = _desktop_identity(connection, supplied)
        return _desktop_store(connection, identity)


@router.post("/api/license/desktop/orders")
def desktop_order(
    payload: DesktopOrderInput,
    request: Request,
    credentials: HTTPAuthorizationCredentials | None = Depends(bearer),
):
    supplied = credentials.credentials if credentials and credentials.scheme.lower() == "bearer" else ""
    if not supplied:
        raise ApiError(401, "UNAUTHORIZED", "需要激活接口返回的 Bearer access token")
    settings = request.app.state.settings
    db = _database(request)
    with closing(connect(settings.database_url)) as connection:
        identity = _desktop_identity(connection, supplied)
        license_user_id = identity["license_user_id"]
        user_id = identity["mt_user_id"]
        org_id = identity["mt_org_id"]
    order = PaymentService(db).create_order(
        user_id=user_id,
        org_id=org_id,
        plan_code=payload.plan_code,
        provider="balance",
        idempotency_key=payload.idempotency_key,
        base_url=public_base_url(request, settings),
        use_balance=True,
    )
    with closing(connect(settings.database_url)) as connection:
        sync_bridge_license(connection, license_user_id)
        connection.commit()
        balance = accounts.balance_of(connection, org_id)
        current = tier_gate.resolve_org_tier(connection, org_id)
    return {
        "order": order,
        "balance": {
            "available_minor": int(balance["available_minor"]),
            "currency": str(balance.get("currency") or "CNY"),
        },
        "current": {
            "tier_id": current["id"],
            "name": current["name"],
            "plan_code": current.get("plan", {}).get("code"),
        },
    }


@router.get("/api/license/models/catalog")
def models_catalog_sync(request: Request, credentials: HTTPAuthorizationCredentials | None = Depends(bearer)):
    """桌面端模型目录同步：已发布模型 + 当前档位 allowed 标记 + 倍率。

    与 /api/license/entitlement 同一 Bearer access token；只读不重签授权。
    官网后台发布/调整模型后，桌面端轮询本端点即可拿到新目录与锁标记。
    """
    supplied = credentials.credentials if credentials and credentials.scheme.lower() == "bearer" else ""
    if not supplied:
        raise ApiError(401, "UNAUTHORIZED", "需要激活接口返回的 Bearer access token")
    with closing(connect(request.app.state.settings.database_url)) as connection:
        license_row = _token_identity(connection, supplied)
        catalog = build_models_catalog(connection, license_row["tier_id"])
        return {
            "tier_id": license_row["tier_id"],
            "models_catalog": catalog,
            "synced_at_ms": int(datetime.now(TZ_UTC_8).timestamp() * 1000),
        }


@router.get("/api/admin/users")
def admin_users(request: Request, _: dict = Depends(require_roles("owner", "operator"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        rows = connection.execute(
            "SELECT u.id, u.email, u.created_at, u.disabled_at, l.id AS license_id, l.tier_id, "
            "l.status AS license_status, l.activated_at, l.revoked_at FROM license_users u "
            "LEFT JOIN licenses l ON l.user_id=u.id ORDER BY u.created_at DESC, u.id"
        ).fetchall()
    return [user_dict(row) for row in rows]


@router.post("/api/admin/users", status_code=201)
def create_user(payload: UserCreateInput, request: Request, _: dict = Depends(require_roles("owner"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        _ensure_buyer_identity(connection)
        connection.execute("BEGIN IMMEDIATE")
        active_tier(connection, payload.tier_id)
        user_id = uuid.uuid4().hex
        license_id = uuid.uuid4().hex
        try:
            connection.execute(
                "INSERT INTO license_users (id, email, password_hash, created_at) VALUES (?, ?, ?, ?)",
                (user_id, payload.email, hash_password(payload.password), timestamp()),
            )
            connection.execute(
                "INSERT INTO licenses (id, user_id, tier_id, activated_at) VALUES (?, ?, ?, ?)",
                (license_id, user_id, payload.tier_id, timestamp()),
            )
        except sqlite3.IntegrityError as exc:
            connection.rollback()
            raise ApiError(409, "LICENSE_USER_EXISTS", "授权账号已存在") from exc
        _link_license_identity(connection, payload.email, user_id)
        write_audit(connection, request, "license.user_create", user_id, "created", {"tier_id": payload.tier_id})
        connection.commit()
        row = connection.execute(
            "SELECT u.id, u.email, u.created_at, u.disabled_at, l.id AS license_id, l.tier_id, "
            "l.status AS license_status, l.activated_at, l.revoked_at FROM license_users u "
            "JOIN licenses l ON l.user_id=u.id WHERE u.id=?",
            (user_id,),
        ).fetchone()
    return user_dict(row)


@router.put("/api/admin/users/{user_id}/license")
def change_user_tier(user_id: str, payload: LicenseTierInput, request: Request, _: dict = Depends(require_roles("owner"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        active_tier(connection, payload.tier_id)
        cursor = connection.execute("UPDATE licenses SET tier_id=? WHERE user_id=?", (payload.tier_id, user_id))
        if cursor.rowcount == 0:
            raise ApiError(404, "LICENSE_NOT_FOUND", "用户授权不存在")
        write_audit(connection, request, "license.tier_change", user_id, "updated", {"tier_id": payload.tier_id})
        connection.commit()
        row = connection.execute(
            "SELECT u.id, u.email, u.created_at, u.disabled_at, l.id AS license_id, l.tier_id, "
            "l.status AS license_status, l.activated_at, l.revoked_at FROM license_users u "
            "JOIN licenses l ON l.user_id=u.id WHERE u.id=?",
            (user_id,),
        ).fetchone()
    return user_dict(row)


@router.post("/api/admin/users/{user_id}/license/revoke")
def revoke_user_license(user_id: str, request: Request, _: dict = Depends(require_roles("owner"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        cursor = connection.execute(
            "UPDATE licenses SET status='revoked', revoked_at=? WHERE user_id=? AND status='active'",
            (timestamp(), user_id),
        )
        if cursor.rowcount == 0:
            raise ApiError(404, "ACTIVE_LICENSE_NOT_FOUND", "用户没有可吊销的有效授权")
        connection.execute("UPDATE activation_tokens SET revoked_at=? WHERE user_id=? AND revoked_at IS NULL", (timestamp(), user_id))
        write_audit(connection, request, "license.revoke", user_id, "revoked", {})
        connection.commit()
    return {"id": user_id, "license_status": "revoked"}


@router.post("/api/admin/license-tiers/{tier_id}/revoke")
def revoke_tier(tier_id: str, request: Request, _: dict = Depends(require_roles("owner"))):
    with closing(connect(request.app.state.settings.database_url)) as connection:
        if connection.execute("SELECT 1 FROM license_tiers WHERE id=?", (tier_id,)).fetchone() is None:
            raise ApiError(404, "LICENSE_TIER_NOT_FOUND", "授权档位不存在")
        connection.execute(
            "INSERT INTO license_tier_revocations (tier_id, revoked_at) VALUES (?, ?) "
            "ON CONFLICT(tier_id) DO UPDATE SET revoked_at=excluded.revoked_at",
            (tier_id, timestamp()),
        )
        write_audit(connection, request, "license_tier.revoke", tier_id, "revoked", {})
        connection.commit()
    return {"id": tier_id, "status": "revoked"}
