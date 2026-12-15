"""超脑控制台 API（本 lane 专属路由）。

只挂本 lane 的路由，用自己的 ``APIRouter``；不 import 其他超脑 lane
的模块，只 import 本包的 ``alerts`` / ``extension_tokens`` /
``kill_switch``，以及仓库既有的 ``app.auth``（owner 鉴权）、
``app.config``（邮件配置唯一读取口）与 ``app.errors``。

接线说明（给合并/部署 lane，不在本 lane 做）：
- 在 ``server/app/main.py`` 的 ``create_app`` 里加
  ``app.include_router(router)``（本文件已自带 ``/api/superbrain`` 前缀）。
- 本 lane 的三个库（``AlertStore`` / ``TokenStore`` /
  ``KillSwitchState``）目前是进程内存态：重启后状态丢失。落库到
  SQLite（建表 + 迁移 + 审计事件写入）是接线待办，见 REPORT.md；
  不要把内存态当成已持久化。
- 告警收件人（Noah 的邮箱）不在代码里写死：取环境变量
  ``SUPERBRAIN_NOTIFY_EMAIL``，未配时即时通道如实返回
  ``NO_NOTIFY_ADDRESS``（未发出），绝不 fallback 到别的地址。
- 扩展侧 UI 占位：扩展本身是另一 lane 在做；本文件只提供扩展可调
  的只读端点（``GET /extension/status``，短期 token 鉴权）与
  kill-switch 状态查询，扩展内不放决策逻辑。

权限：
- 管理台端点：``require_roles("owner")``（Noah 本人）。
- 扩展端点：``Authorization: Bearer sb_...`` 短期 token，且每次都用
  ``extension_tokens.can_access_path()`` 再拦一道——token 只能调
  ``/api/superbrain/*``，不能调用户 / 财务 / 支付接口。
"""

from __future__ import annotations

import os
from datetime import datetime, timedelta, timezone

from fastapi import APIRouter, Depends, Request
from pydantic import BaseModel, ConfigDict, Field

from ..auth import require_roles
from ..config import mail_settings
from ..errors import ApiError
from .alerts import (
    AlertDispatcher, AlertRecord, AlertSeverity, AlertStore, MailChannel,
    alert_public_view,
)
from .extension_tokens import TokenStore, can_access_path
from .kill_switch import KillSwitchState

router = APIRouter(prefix="/api/superbrain", tags=["superbrain"])

# 进程内存态单例（见模块 docstring：落库是接线待办）。
alert_store = AlertStore()
token_store = TokenStore(os.environ.get(
    "SUPERBRAIN_TOKEN_DB", "/var/lib/marguerite-site/superbrain-tokens.json"))
kill_switch = KillSwitchState()


def _mail_channel() -> MailChannel:
    return MailChannel(mail_settings())


def _dispatcher() -> AlertDispatcher:
    return AlertDispatcher(
        alert_store, _mail_channel(),
        notify_to=os.environ.get("SUPERBRAIN_NOTIFY_EMAIL", "").strip())


def _owner(request: Request) -> dict:
    """管理台端点统一取操作人身份（owner 会话）。"""
    identity = getattr(request.state, "admin_identity", None) or {}
    return identity


def _actor(request: Request) -> str:
    token = getattr(request.state, "superbrain_token", None)
    if token:
        return f"extension:{token.get('device_id') or 'unknown'}"
    identity = _owner(request)
    return str(identity.get("admin_email") or identity.get("admin_id")
               or "noah")


def owner_or_extension(request: Request) -> dict:
    """owner 会话或扩展 token 二选一；token 必须带 act 权限才放行。"""
    auth = request.headers.get("authorization", "")
    if auth.startswith("Bearer "):
        token = require_extension_token(request)
        if "superbrain:act" not in (token.get("scopes") or []):
            raise ApiError(403, "TOKEN_SCOPE_FORBIDDEN", "这条 token 没有动作权限")
        request.state.superbrain_token = token
        return token
    from ..auth import require_admin
    identity = require_admin(request)
    if identity.get("admin_role") != "owner":
        raise ApiError(403, "RBAC_FORBIDDEN", "需要 owner")
    return identity


def require_extension_token(request: Request) -> dict:
    """扩展 token 鉴权：Bearer sb_... + 设备绑定 + 路径边界复核。"""
    auth = request.headers.get("authorization", "")
    if not auth.startswith("Bearer "):
        raise ApiError(401, "UNAUTHORIZED", "需要扩展 API token")
    plaintext = auth[len("Bearer "):].strip()
    device_id = request.headers.get("x-superbrain-device", "").strip() or None
    record = token_store.verify(plaintext, device_id=device_id)
    if record is None:
        raise ApiError(401, "UNAUTHORIZED", "扩展 token 无效、已过期、已吊销或设备不符")
    if not can_access_path(request.url.path):
        raise ApiError(403, "TOKEN_SCOPE_FORBIDDEN",
                       "扩展 token 只能调超脑接口，不能调用户 / 财务 / 支付接口")
    return {"device_id": record.device_id, "scopes": list(record.scopes)}


# -- 输入模型 --------------------------------------------------------------------

class AlertInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    name: str = Field(min_length=1, max_length=200)
    service: str = Field(min_length=1, max_length=200)
    severity: AlertSeverity = AlertSeverity.INFO
    env: str = Field(default="prod", max_length=40)
    region: str = Field(default="default", max_length=40)
    root_cause: str = Field(default="", max_length=500)
    runbook: str = Field(default="", max_length=1000)


class FalsePositiveInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    note: str = Field(default="", max_length=500)


class KillSwitchInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    reason: str = Field(default="", max_length=500)


class TokenIssueInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    device_id: str = Field(min_length=1, max_length=200)
    device_label: str = Field(default="", max_length=200)
    ttl_hours: int = Field(default=24, ge=1, le=168)


# -- 状态与告警 -------------------------------------------------------------------

@router.get("/status")
def superbrain_status(request: Request,
                      _: dict = Depends(require_roles("owner"))):
    """超脑总览：kill-switch 状态 + 邮件通道诚实状态 + 计数（只报异常与待决）。"""
    channel = _mail_channel()
    return {
        "kill_switch": kill_switch.status(),
        "mail": channel.status(),
        "notify_configured": bool(os.environ.get("SUPERBRAIN_NOTIFY_EMAIL", "").strip()),
        "alerts_unacknowledged": len(alert_store.unacknowledged()),
        "alerts_total": len(alert_store.alerts),
        "abnormal_timeline": len(alert_store.abnormal_timeline()),
        "tokens_active": token_store.active_count(),
        "due_escalations": len(alert_store.due_escalations()),
    }


@router.get("/extension/status")
def extension_status(request: Request,
                     token: dict = Depends(require_extension_token)):
    """扩展只读状态（短期 token 鉴权；扩展侧只展示，不做决策）。"""
    return {
        "kill_switch_mode": kill_switch.mode.value,
        "defense_effective_mode": kill_switch.defense_effective_mode(),
        "alerts_unacknowledged": len(alert_store.unacknowledged()),
        "due_escalations": len(alert_store.due_escalations()),
        "mail_delivers": _mail_channel().status()["delivers_mail"],
        "device_id": token["device_id"],
        "recent_alerts": [alert_public_view(a) for a in alert_store.alerts[-8:]][::-1],
        "timeline": [{"service": e.service, "status": e.status,
                      "created_at": e.created_at}
                     for e in alert_store.abnormal_timeline()[-6:]],
    }


@router.get("/alerts")
def list_alerts(request: Request,
                _: dict = Depends(owner_or_extension)):
    return {
        "alerts": [alert_public_view(a) for a in alert_store.alerts],
        # 待升级：应升到即时通道、尚未确认、且还没走邮件的告警。
        # 与 /status 里的计数同源，这里给出可操作的清单。
        "due_escalations": [alert_public_view(a) for a in alert_store.due_escalations()],
        "abnormal_timeline": [
            {"service": e.service, "status": e.status,
             "evidence": e.evidence, "created_at": e.created_at}
            for e in alert_store.abnormal_timeline()],
        "false_positive_log": list(alert_store.false_positive_log),
    }


@router.post("/alerts")
def ingest_alert(payload: AlertInput, request: Request,
                 _: dict = Depends(require_roles("owner"))):
    """收一条告警：去重 → 定通道 → 需要时发邮件。返回诚实派发结果。"""
    alert = AlertRecord(
        name=payload.name, service=payload.service,
        severity=payload.severity, env=payload.env,
        region=payload.region, root_cause=payload.root_cause,
        runbook=payload.runbook,
        created_at=datetime.now(timezone.utc).isoformat(),
    )
    decision = _dispatcher().dispatch(alert)
    return {"alert": alert_public_view(alert),
            "dispatch": {"action": decision.action, "channel": decision.channel,
                         "delivered": decision.delivered,
                         "reason": decision.reason, "detail": decision.detail}}


@router.post("/alerts/{alert_key:path}/acknowledge")
def acknowledge_alert(alert_key: str, request: Request,
                      _: dict = Depends(owner_or_extension)):
    for alert in alert_store.alerts:
        if alert.key() == alert_key:
            alert.acknowledge(by=_actor(request))
            return {"alert": alert_public_view(alert)}
    raise ApiError(404, "ALERT_NOT_FOUND", "告警不存在")


@router.post("/alerts/{root_cause:path}/false-positive")
def mark_false_positive(root_cause: str, payload: FalsePositiveInput,
                        request: Request,
                        _: dict = Depends(owner_or_extension)):
    """Noah 点“误报”：该根因规则自动降档一级并记录（见 alerts.py）。"""
    entry = alert_store.mark_false_positive(
        root_cause=root_cause, by=_actor(request), note=payload.note)
    return {"false_positive": entry}


@router.get("/alerts/digest")
def morning_digest(request: Request,
                   _: dict = Depends(owner_or_extension)):
    """每天一封晨报的内容：未确认 + 被压住的重复数 + 异常时间线计数。"""
    return alert_store.morning_digest()


@router.post("/alerts/escalate-due")
def escalate_due(request: Request,
                 _: dict = Depends(require_roles("owner"))):
    """手动触发一次到期升级扫描（定时任务调同一逻辑）。"""
    results = _dispatcher().escalate_due()
    return {"escalated": [
        {"alert_key": r.alert_key, "action": r.action,
         "delivered": r.delivered, "reason": r.reason, "detail": r.detail}
        for r in results]}


# -- kill-switch -------------------------------------------------------------------

@router.get("/kill-switch")
def get_kill_switch(request: Request,
                    _: dict = Depends(require_roles("owner"))):
    return kill_switch.status()


@router.post("/kill-switch/stop-defense")
def stop_defense(payload: KillSwitchInput, request: Request,
                 _: dict = Depends(owner_or_extension)):
    return kill_switch.stop_defense(by=_actor(request), reason=payload.reason)


@router.post("/kill-switch/takeover")
def takeover(payload: KillSwitchInput, request: Request,
             _: dict = Depends(owner_or_extension)):
    return kill_switch.takeover(by=_actor(request), reason=payload.reason)


@router.post("/kill-switch/resume")
def resume(payload: KillSwitchInput, request: Request,
           _: dict = Depends(owner_or_extension)):
    return kill_switch.resume(by=_actor(request), reason=payload.reason)


# -- 扩展 token ----------------------------------------------------------------------

@router.post("/tokens")
def issue_token(payload: TokenIssueInput, request: Request,
                _: dict = Depends(require_roles("owner"))):
    """签发扩展 token。明文只在本次响应里返回一次，服务端只存哈希。"""
    try:
        issued = token_store.issue(
            device_id=payload.device_id, device_label=payload.device_label,
            issued_by=_actor(request),
            ttl=timedelta(hours=payload.ttl_hours))
    except ValueError as exc:
        raise ApiError(422, "TOKEN_ISSUE_INVALID", str(exc)) from exc
    return {"token": issued.plaintext, "record": issued.record.public_view(),
            "warning": "token 明文只显示一次，请立即交给扩展保存；"
                       "服务端不存明文，丢失后只能重新签发。"}


@router.get("/tokens")
def list_tokens(request: Request,
                _: dict = Depends(require_roles("owner"))):
    return {"tokens": token_store.list_tokens()}


@router.post("/tokens/{token_id}/revoke")
def revoke_token(token_id: str, request: Request,
                 _: dict = Depends(require_roles("owner"))):
    revoked = token_store.revoke(token_id)
    if not revoked:
        raise ApiError(404, "TOKEN_NOT_FOUND", "token 不存在或已吊销")
    return {"token_id": token_id, "revoked": True}


@router.post("/tokens/revoke-all")
def revoke_all_tokens(request: Request,
                      _: dict = Depends(require_roles("owner"))):
    return {"revoked_count": token_store.revoke_all()}
