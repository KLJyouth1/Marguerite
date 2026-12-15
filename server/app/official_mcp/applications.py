"""开发者申请、人工审核与 Key 生命周期服务。

所有函数接收调用方的数据库连接；写多表的操作必须由主会话放在同一个
``BEGIN IMMEDIATE``/数据库事务中。函数本身不 commit，避免破坏调用方事务边界。
"""

from __future__ import annotations

import hashlib
import json
import re
from typing import Any
from urllib.parse import urlsplit

from app.multitenant.util import new_id, now_ms

from .errors import HTTP_UNPROCESSABLE_ENTITY, MCPError
from .keys import (
    DEFAULT_RPM,
    DEFAULT_SCOPES,
    actor_id,
    is_admin,
    issue_key,
    key_view,
    normalize_scopes,
    parse_scopes,
    READ_SCOPES,
    require_admin,
    require_manage,
    revoke_key,
    rotate_key,
    pause_key,
    resume_key,
    write_audit,
)

STATUS_PENDING = "pending"
STATUS_APPROVED = "approved"
STATUS_REJECTED = "rejected"
APPLICATION_STATUSES = frozenset({STATUS_PENDING, STATUS_APPROVED, STATUS_REJECTED})

# 命中后一律人工复核，即使上下文是否定句也不自动放行（宁可误转人工）。
HIGH_RISK_KEYWORDS = (
    "荐股", "代客理财", "自动交易", "内幕", "保证收益", "稳赚", "包赚", "保本",
    "收益承诺", "承诺收益", "拉升", "庄家", "跟单", "喊单", "付费群", "代操盘",
    "买卖点", "实时荐股", "代客下单", "真实交易", "券商下单", "自动下单",
    "股票推荐", "收费推荐", "分成", "收益率保证", "无风险收益",
)
EMAIL_RE = re.compile(r"^[^\s@]+@[^\s@]+\.[^\s@]+$")
MAX_PURPOSE_LENGTH = 4000
MAX_SCENE_LENGTH = 1000
MAX_URL_LENGTH = 1000
MAX_IDEMPOTENCY_LENGTH = 160
CLAIM_TTL_SECONDS = 15 * 60
DEFAULT_APPLICATION_PAGE_LIMIT = 100
MIN_APPLICATION_PAGE_LIMIT = 1
MAX_APPLICATION_PAGE_LIMIT = 500


def detect_high_risk(purpose: str, scene: str = "", website_url: str = "") -> list[str]:
    text = "\n".join((purpose or "", scene or "", website_url or "")).lower()
    return [keyword for keyword in HIGH_RISK_KEYWORDS if keyword.lower() in text]


def risk_fingerprint(purpose: str, scene: str, website_url: str) -> str:
    normalized = "\n".join(
        item.strip().lower() for item in (purpose or "", scene or "", website_url or "")
    )
    return hashlib.sha256(normalized.encode("utf-8")).hexdigest()


def _validate_submission(
    *, user_id: str, email: str, purpose: str, website_url: str, scene: str,
    agreement_version: str, idempotency_key: str, email_verified: bool,
    agreement_accepted: bool,
) -> None:
    if not user_id:
        raise MCPError(401, "UNAUTHORIZED", "需要登录后提交申请")
    if not email_verified:
        raise MCPError(403, "EMAIL_NOT_VERIFIED", "请先完成邮箱验证再提交 MCP 申请")
    if agreement_accepted is not True or not agreement_version:
        raise MCPError(428, "AGREEMENT_REQUIRED", "必须同意当前接入协议并记录版本")
    email_value = (email or "").strip().lower()
    if len(email_value) > 320 or not EMAIL_RE.fullmatch(email_value):
        raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "EMAIL_INVALID", "邮箱格式不正确")
    purpose_value = (purpose or "").strip()
    if len(purpose_value) < 2:
        raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "PURPOSE_REQUIRED", "请填写用途")
    if len(purpose_value) > MAX_PURPOSE_LENGTH:
        raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "PURPOSE_TOO_LONG", f"用途最多 {MAX_PURPOSE_LENGTH} 字")
    if len(scene or "") > MAX_SCENE_LENGTH:
        raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "SCENE_TOO_LONG", f"场景说明最多 {MAX_SCENE_LENGTH} 字")
    url = (website_url or "").strip()
    if url:
        if len(url) > MAX_URL_LENGTH:
            raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "WEBSITE_TOO_LONG", "网站地址过长")
        parsed = urlsplit(url)
        if parsed.scheme not in {"http", "https"} or not parsed.hostname or parsed.username:
            raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "WEBSITE_INVALID", "网站地址必须是不含凭据的 http(s) URL")
    idem = str(idempotency_key or "").strip()
    if not idem or len(idem) > MAX_IDEMPOTENCY_LENGTH:
        raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "IDEMPOTENCY_KEY_INVALID", "缺少或非法幂等键")


def get_application_row(connection, application_id: str) -> Any:
    row = connection.execute(
        "SELECT * FROM mcp_developer_applications WHERE id=?", (application_id,)
    ).fetchone()
    if row is None:
        raise MCPError(404, "APPLICATION_NOT_FOUND", "MCP 申请不存在")
    return row


def application_view(row: Any, *, admin: bool = False) -> dict[str, Any]:
    value = dict(row)
    try:
        flags = json.loads(value.get("risk_flags_json") or "[]")
    except (TypeError, ValueError):
        flags = []
    result = {
        "id": value["id"],
        "user_id": value["user_id"],
        "org_id": value.get("org_id"),
        "email": value["email"],
        "email_verified": bool(value.get("email_verified")),
        "purpose": value["purpose"],
        "website_url": value.get("website_url") or "",
        "scene": value.get("scene") or "",
        "agreement_version": value["agreement_version"],
        "status": value["status"],
        "risk_level": value.get("risk_level") or "low",
        "risk_flags": flags,
        "review_reason": value.get("review_reason") or "",
        "active_key_id": value.get("active_key_id"),
        "issued_count": int(value.get("issued_count") or 0),
        "created_at_ms": value["created_at_ms"],
        "updated_at_ms": value["updated_at_ms"],
        "reviewed_at_ms": value.get("reviewed_at_ms"),
    }
    if admin:
        result.update({
            "reviewed_by": value.get("reviewed_by"),
            "risk_hash": value.get("risk_hash") or "",
            "idempotency_key": value["idempotency_key"],
        })
    return result


def get_application(connection, application_id: str, *, actor: Any) -> dict[str, Any]:
    from .keys import is_admin

    row = get_application_row(connection, application_id)
    value = dict(row)
    if not is_admin(actor):
        require_manage(actor, value)
    return application_view(row, admin=is_admin(actor))


def get_own_application(connection, *, user_id: str) -> dict[str, Any] | None:
    row = connection.execute(
        "SELECT * FROM mcp_developer_applications WHERE user_id=?", (user_id,)
    ).fetchone()
    return application_view(row) if row is not None else None


def list_applications(
    connection, *, actor: Any, status: str | None = None,
    limit: int = DEFAULT_APPLICATION_PAGE_LIMIT, offset: int = 0,
) -> list[dict[str, Any]]:
    from .keys import is_admin

    if status is not None and status not in APPLICATION_STATUSES:
        raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "STATUS_INVALID", "申请状态非法")
    try:
        limit_value = max(MIN_APPLICATION_PAGE_LIMIT, min(int(limit), MAX_APPLICATION_PAGE_LIMIT))
        offset_value = max(0, int(offset))
    except (TypeError, ValueError) as exc:
        raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "PAGINATION_INVALID", "分页参数非法") from exc
    if is_admin(actor):
        where = " WHERE status=?" if status else ""
        params: list[Any] = [status] if status else []
        rows = connection.execute(
            f"SELECT * FROM mcp_developer_applications{where} "
            "ORDER BY created_at_ms DESC LIMIT ? OFFSET ?",
            (*params, limit_value, offset_value),
        ).fetchall()
        return [application_view(row, admin=True) for row in rows]
    uid = actor_id(actor)
    if not uid:
        raise MCPError(401, "UNAUTHORIZED", "需要登录")
    rows = connection.execute(
        "SELECT * FROM mcp_developer_applications WHERE user_id=? ORDER BY created_at_ms DESC",
        (uid,),
    ).fetchall()
    return [application_view(row) for row in rows]


def _claim_for_key(
    connection,
    *,
    application: dict[str, Any],
    key: dict[str, Any],
    plaintext: str,
    claim_cipher: Any,
    now: int,
) -> dict[str, Any] | None:
    if claim_cipher is None:
        return None
    from .claims import create_claim_for_key

    created = create_claim_for_key(
        connection,
        key=key,
        user_id=application["user_id"],
        application_id=application["id"],
        email=application["email"],
        plaintext=plaintext,
        cipher=claim_cipher,
        ttl_seconds=CLAIM_TTL_SECONDS,
        now=now,
    )
    return {"id": created["claim"]["id"], "token": created["token"],
            "expires_at_ms": created["claim"]["expires_at_ms"]}


def _issue_application_key(
    connection,
    row: Any,
    *,
    actor: Any,
    scopes: Any,
    rpm: int,
    expires_at_ms: int | None,
    reason: str,
    claim_cipher: Any,
    now: int,
) -> tuple[str, dict[str, Any], dict[str, Any] | None]:
    application = dict(row)
    plaintext, key = issue_key(
        connection,
        application_id=application["id"], user_id=application["user_id"],
        org_id=application.get("org_id"), name="default", scopes=scopes or DEFAULT_SCOPES,
        rpm=rpm, expires_at_ms=expires_at_ms,
        created_by=actor_id(actor) or "system", now=now,
    )
    connection.execute(
        "UPDATE mcp_developer_applications SET active_key_id=?,issued_count=issued_count+1,"
        "updated_at_ms=? WHERE id=?",
        (key["id"], now, application["id"]),
    )
    write_audit(
        connection, action="application.key.issue", result="success", key=key,
        actor=actor, detail={"reason": reason}, now=now,
    )
    claim = _claim_for_key(
        connection, application=application, key=key, plaintext=plaintext,
        claim_cipher=claim_cipher, now=now,
    )
    return plaintext, key, claim


def submit_application(
    connection,
    *,
    user_id: str,
    email: str,
    purpose: str,
    agreement_version: str,
    idempotency_key: str,
    org_id: str | None = None,
    website_url: str = "",
    website: str | None = None,
    scene: str = "",
    email_verified: bool = False,
    agreement_accepted: bool = True,
    auto_approve: bool | None = None,  # 兼容旧调用；服务端忽略，禁止客户端决定审核
    scopes: Any = None,
    rpm: int = DEFAULT_RPM,
    server_default_rpm: int = DEFAULT_RPM,
    claim_cipher: Any = None,
    actor: Any = None,
    now: int | None = None,
) -> dict[str, Any]:
    """提交自助申请；同一用户重复提交只返回原申请，不签发新 Key/claim。

    自动批准只由服务端风控决定：已验证邮箱 + 低风险。调用方不能通过
    ``auto_approve``、scopes 或 rpm 提权；保留 ``**kwargs`` 兼容性也不读取
    客户端审核开关。非管理员只能签发默认只读 scopes 和默认 RPM。
    ``claim_cipher`` 存在时才创建可邮件投递的加密领取记录。
    """
    url = website_url if website is None else website
    _validate_submission(
        user_id=user_id, email=email, purpose=purpose, website_url=url or "", scene=scene,
        agreement_version=agreement_version, idempotency_key=idempotency_key,
        email_verified=email_verified, agreement_accepted=agreement_accepted,
    )
    at = int(now if now is not None else now_ms())
    existing = connection.execute(
        "SELECT * FROM mcp_developer_applications WHERE user_id=?", (user_id,)
    ).fetchone()
    if existing is not None:
        # 明文 Key 与 claim token 只在首次签发响应中出现；重放绝不回显。
        return {
            "application": application_view(existing),
            "created": False,
            "idempotent_replay": True,
            "key": None,
            "key_info": None,
            "claim": None,
        }

    flags = detect_high_risk(purpose, scene, url or "")
    risk_level = "high" if flags else "low"
    # 审核策略只由服务端风控决定；auto_approve 参数故意不参与判断。
    should_approve = not flags
    status = STATUS_APPROVED if should_approve else STATUS_PENDING
    application_id = new_id()
    reviewer = "system" if should_approve else None
    review_reason = "auto:email_verified:low_risk" if should_approve else (
        "high_risk_keyword:" + ",".join(flags) if flags else "manual_review_required"
    )
    fingerprint = risk_fingerprint(purpose, scene, url or "")
    requested_scopes: list[str] | None = None
    trusted_default_rpm: int | None = None
    if should_approve:
        # 在写申请/审计前完成参数与权限校验，拒绝时不留下半条申请。
        requested_scopes = normalize_scopes(scopes) if scopes is not None else list(READ_SCOPES)
        if any(scope not in READ_SCOPES for scope in requested_scopes):
            raise MCPError(403, "SELF_SERVICE_SCOPE_FORBIDDEN",
                           "backtest.run、paper.trade 等特权 scope 只能由管理员审核授予")
        try:
            requested_rpm = int(rpm)
            trusted_default_rpm = int(server_default_rpm)
        except (TypeError, ValueError) as exc:
            raise MCPError(422, "RPM_INVALID", "rpm 与服务端默认 rpm 必须是整数") from exc
        if requested_rpm != trusted_default_rpm:
            raise MCPError(403, "SELF_SERVICE_RPM_FORBIDDEN",
                           "普通开发者 RPM 由服务端配额决定，不能自行提高、降低或设为 0")
    connection.execute(
        """INSERT INTO mcp_developer_applications
        (id,user_id,org_id,email,email_verified,purpose,website_url,scene,agreement_version,
         idempotency_key,status,risk_level,risk_flags_json,risk_hash,review_reason,reviewed_by,
         reviewed_at_ms,created_at_ms,updated_at_ms)
        VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)""",
        (
            application_id, user_id, org_id, email.strip().lower(), 1 if email_verified else 0,
            purpose.strip(), (url or "").strip(), scene.strip(), agreement_version.strip(),
            idempotency_key.strip(), status, risk_level,
            json.dumps(flags, ensure_ascii=False), fingerprint, review_reason, reviewer,
            at if should_approve else None, at, at,
        ),
    )
    row = get_application_row(connection, application_id)
    write_audit(
        connection, action="application.submit", result=status,
        application_id=application_id, user_id=user_id, org_id=org_id,
        actor=actor or {"user_id": user_id},
        detail={"risk_level": risk_level, "risk_flags": flags,
                "agreement_version": agreement_version}, now=at,
    )
    plaintext: str | None = None
    key_info: dict[str, Any] | None = None
    claim: dict[str, Any] | None = None
    if should_approve:
        assert requested_scopes is not None and trusted_default_rpm is not None
        plaintext, key_info, claim = _issue_application_key(
            connection, row, actor=actor or {"user_id": user_id}, scopes=requested_scopes,
            rpm=trusted_default_rpm,
            expires_at_ms=None, reason=review_reason, claim_cipher=claim_cipher, now=at,
        )
        connection.execute(
            "UPDATE mcp_developer_applications SET reviewed_by='system',reviewed_at_ms=? WHERE id=?",
            (at, application_id),
        )
        write_audit(
            connection, action="application.auto_approve", result="approved",
            application_id=application_id, user_id=user_id, org_id=org_id,
            actor={"id": "system", "is_admin": True}, detail={"reason": review_reason}, now=at,
        )
        row = get_application_row(connection, application_id)
    return {
        "application": application_view(row),
        "created": True,
        "idempotent_replay": False,
        "key": plaintext,
        "key_info": key_info,
        "claim": claim,
    }


def approve_application(
    connection,
    application_id: str,
    *,
    reviewer: Any,
    reason: str = "manual_review_passed",
    scopes: Any = None,
    rpm: int = DEFAULT_RPM,
    expires_at_ms: int | None = None,
    claim_cipher: Any = None,
    now: int | None = None,
) -> dict[str, Any]:
    require_admin(reviewer)
    row = get_application_row(connection, application_id)
    value = dict(row)
    at = int(now if now is not None else now_ms())
    if value["status"] == STATUS_REJECTED:
        raise MCPError(409, "APPLICATION_REJECTED", "已拒绝的申请不能直接批准")
    if value["status"] == STATUS_APPROVED and value.get("active_key_id"):
        key = connection.execute(
            "SELECT * FROM mcp_api_keys WHERE id=?", (value["active_key_id"],)
        ).fetchone()
        return {"application": application_view(row, admin=True), "created": False,
                "key": None, "key_info": key_view(key) if key is not None else None,
                "claim": None}
    if value["status"] != STATUS_APPROVED:
        connection.execute(
            """UPDATE mcp_developer_applications SET status='approved',reviewed_by=?,
               reviewed_at_ms=?,review_reason=?,updated_at_ms=? WHERE id=?""",
            (actor_id(reviewer) or "admin", at, str(reason)[:500], at, application_id),
        )
    row = get_application_row(connection, application_id)
    plaintext, key_info, claim = _issue_application_key(
        connection, row, actor=reviewer, scopes=scopes, rpm=rpm,
        expires_at_ms=expires_at_ms, reason=str(reason)[:200],
        claim_cipher=claim_cipher, now=at,
    )
    write_audit(
        connection, action="application.approve", result="approved",
        application_id=application_id, user_id=value["user_id"], org_id=value.get("org_id"),
        actor=reviewer, detail={"reason": str(reason)[:200]}, now=at,
    )
    return {"application": application_view(get_application_row(connection, application_id), admin=True),
            "created": True, "key": plaintext, "key_info": key_info, "claim": claim}


def reject_application(
    connection, application_id: str, *, reviewer: Any,
    reason: str = "manual_review_rejected", now: int | None = None,
) -> dict[str, Any]:
    require_admin(reviewer)
    row = get_application_row(connection, application_id)
    value = dict(row)
    if value["status"] == STATUS_APPROVED:
        raise MCPError(409, "APPLICATION_ALREADY_APPROVED", "已批准申请需先吊销 Key，不能改为拒绝")
    at = int(now if now is not None else now_ms())
    if value["status"] != STATUS_REJECTED:
        connection.execute(
            """UPDATE mcp_developer_applications SET status='rejected',reviewed_by=?,
               reviewed_at_ms=?,review_reason=?,updated_at_ms=? WHERE id=?""",
            (actor_id(reviewer) or "admin", at, str(reason)[:500], at, application_id),
        )
        write_audit(
            connection, action="application.reject", result="rejected",
            application_id=application_id, user_id=value["user_id"], org_id=value.get("org_id"),
            actor=reviewer, detail={"reason": str(reason)[:200]}, now=at,
        )
    return application_view(get_application_row(connection, application_id), admin=True)


def create_key_for_application(
    connection, application_id: str, *, actor: Any, scopes: Any = None,
    rpm: int | None = None, expires_at_ms: int | None = None,
    claim_cipher: Any = None, now: int | None = None,
) -> dict[str, Any]:
    row = get_application_row(connection, application_id)
    value = dict(row)
    require_manage(actor, value)
    if row["status"] != STATUS_APPROVED:
        raise MCPError(409, "APPLICATION_NOT_APPROVED", "申请未批准，不能签发 Key")
    admin_actor = is_admin(actor)
    active = None
    if value.get("active_key_id"):
        active = connection.execute(
            "SELECT * FROM mcp_api_keys WHERE id=?", (value["active_key_id"],)
        ).fetchone()
    if active is None:
        # 吊销会清空 active_key_id；最近签发的 Key 仍是该申请的权限/配额来源。
        # 只继承管理员已授予的策略，绝不从请求体读取 scopes/rpm。
        active = connection.execute(
            "SELECT * FROM mcp_api_keys WHERE application_id=? ORDER BY created_at_ms DESC,rowid DESC LIMIT 1",
            (application_id,),
        ).fetchone()
    if not admin_actor:
        # 普通用户新增 Key 只能继承当前批准 Key 的权限与配额，不能自行扩权。
        if active is not None and active["suspended_at_ms"] is not None:
            raise MCPError(409, "KEY_SUSPENDED", "Key 已被暂停，不能自行签发新 Key；请联系管理员复核")
        revoked_by = str(active["revoked_by"] or "") if active is not None else ""
        if active is not None and active["revoked_at_ms"] is not None and revoked_by.startswith("admin:"):
            raise MCPError(403, "ADMIN_REVIEW_REQUIRED", "Key 已被管理员吊销，不能自行重新签发")
        allowed_scopes = parse_scopes(active) if active is not None else list(READ_SCOPES)
        allowed_rpm = int(active["rpm"]) if active is not None else DEFAULT_RPM
        if scopes is not None and normalize_scopes(scopes) != sorted(set(allowed_scopes)):
            raise MCPError(403, "SELF_SERVICE_SCOPE_FORBIDDEN", "普通用户不能自行扩大 Key scope")
        if rpm is not None and int(rpm) != allowed_rpm:
            raise MCPError(403, "SELF_SERVICE_RPM_FORBIDDEN", "普通用户不能自行修改 Key RPM")
        scopes, rpm = allowed_scopes, allowed_rpm
    else:
        scopes = scopes if scopes is not None else DEFAULT_SCOPES
        rpm = rpm if rpm is not None else DEFAULT_RPM
    at = int(now if now is not None else now_ms())
    reason = "admin_create_key" if admin_actor else "user_create_key"
    plaintext, key_info, claim = _issue_application_key(
        connection, row, actor=actor, scopes=scopes, rpm=rpm,
        expires_at_ms=expires_at_ms, reason=reason, claim_cipher=claim_cipher, now=at,
    )
    return {"key": plaintext, "key_info": key_info, "claim": claim,
            "plaintext_shown_once": True}


def rotate_application_key(
    connection, application_id: str, *, actor: Any,
    expires_at_ms: int | None = None, now: int | None = None,
) -> dict[str, Any]:
    row = get_application_row(connection, application_id)
    require_manage(actor, dict(row))
    if not row["active_key_id"]:
        raise MCPError(404, "ACTIVE_KEY_NOT_FOUND", "申请没有可轮换的活动 Key")
    result = rotate_key(
        connection, row["active_key_id"], actor=actor,
        expires_at_ms=expires_at_ms, now=now,
    )
    # rotate_key 已增加 issued_count；这里只同步当前活动 Key，避免重复计数。
    connection.execute(
        "UPDATE mcp_developer_applications SET active_key_id=?,updated_at_ms=? "
        "WHERE id=? AND active_key_id=?",
        (result["key_info"]["id"], int(now if now is not None else now_ms()),
         application_id, row["active_key_id"]),
    )
    return result


def revoke_application(
    connection, application_id: str, *, actor: Any, reason: str = "",
    now: int | None = None,
) -> dict[str, Any]:
    """吊销该申请下全部未吊销 Key；申请审核状态保持 pending/approved/rejected。"""
    row = get_application_row(connection, application_id)
    value = dict(row)
    require_manage(actor, value)
    at = int(now if now is not None else now_ms())
    rows = connection.execute(
        "SELECT id FROM mcp_api_keys WHERE application_id=? AND revoked_at_ms IS NULL",
        (application_id,),
    ).fetchall()
    revoked = []
    for item in rows:
        revoked.append(revoke_key(connection, item["id"], actor=actor, reason=reason, now=at))
    connection.execute(
        "UPDATE mcp_developer_applications SET active_key_id=NULL,updated_at_ms=? WHERE id=?",
        (at, application_id),
    )
    write_audit(
        connection, action="application.revoke", result="success", application_id=application_id,
        user_id=value["user_id"], org_id=value.get("org_id"), actor=actor,
        detail={"reason": str(reason)[:200], "revoked_count": len(revoked)}, now=at,
    )
    return {"application": application_view(get_application_row(connection, application_id),
                                             admin=bool(isinstance(actor, dict) and actor.get("is_admin"))),
            "revoked_keys": revoked}


def suspend_user_keys(
    connection, target_user_id: str, *, actor: Any, reason: str = "",
    now: int | None = None,
) -> list[dict[str, Any]]:
    """管理员暂停某用户全部活动 Key；不改变申请审核状态。"""
    require_admin(actor)
    if not target_user_id:
        raise MCPError(HTTP_UNPROCESSABLE_ENTITY, "USER_ID_REQUIRED", "缺少目标用户")
    rows = connection.execute(
        "SELECT id FROM mcp_api_keys WHERE user_id=? AND revoked_at_ms IS NULL "
        "AND suspended_at_ms IS NULL",
        (target_user_id,),
    ).fetchall()
    result = [pause_key(connection, row["id"], actor=actor, reason=reason, now=now) for row in rows]
    write_audit(
        connection, action="user.keys.suspend", result="success", user_id=target_user_id,
        actor=actor, detail={"reason": str(reason)[:200], "count": len(result)},
        now=int(now if now is not None else now_ms()),
    )
    return result


def resume_user_keys(
    connection, target_user_id: str, *, actor: Any, reason: str = "",
    now: int | None = None,
) -> list[dict[str, Any]]:
    require_admin(actor)
    rows = connection.execute(
        "SELECT id FROM mcp_api_keys WHERE user_id=? AND revoked_at_ms IS NULL "
        "AND suspended_at_ms IS NOT NULL",
        (target_user_id,),
    ).fetchall()
    result = [resume_key(connection, row["id"], actor=actor, reason=reason, now=now) for row in rows]
    write_audit(
        connection, action="user.keys.resume", result="success", user_id=target_user_id,
        actor=actor, detail={"reason": str(reason)[:200], "count": len(result)},
        now=int(now if now is not None else now_ms()),
    )
    return result
