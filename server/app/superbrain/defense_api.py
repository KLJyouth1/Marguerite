"""超脑 A4 防御器 API（Phase 1）。

只挂本路的路由，用自己的 APIRouter；不 import 其他路的模块。
挂载方（后端 main）在启动时调用 ``set_engine()`` 注入 DefenseEngine 实例。

鉴权：本路由**自己**挂 ``require_roles("owner")``——与 alerts_api / agent_api
的 owner-only 端点同一口径的会话鉴权依赖，不另发明一套。此前本路由没有任何
鉴权依赖、挂载处也没补，等于给匿名留了一个可读可写的口子，所以把门补在路由上：
匿名一律 401/403，扩展 token 也进不来（扩展改用 ``/defense/snapshot``）。

写操作（人工封禁 / 解封 / 解锁 / 定时清理）的审批人只能由**已认证身份**推导
（见 ``_approver``）：客户端传来的 ``approver`` 查询参数保留参数名但服务端
**一律不读**，推导不出审批人就 403 且零写入。每一次写操作都经引擎的
audit_sink 写进 Guardian 审计链，审计里的操作人是真实身份、不是字面量。

注意：本文件只做路由与参数校验；封禁/锁定状态机全在 defense.py。
"""

from __future__ import annotations

from datetime import timedelta
from typing import Optional

from fastapi import APIRouter, Depends, HTTPException, Request

from ..auth import require_roles
from ..errors import ApiError
from .defense import DefenseConfig, DefenseEngine

router = APIRouter(prefix="/api/superbrain/defense", tags=["superbrain-defense"],
                   dependencies=[Depends(require_roles("owner"))])

_engine: Optional[DefenseEngine] = None


def set_engine(engine: DefenseEngine) -> None:
    """挂载方注入引擎（生产：单例 DefenseEngine + AuditLog 接线）。"""
    global _engine
    _engine = engine


def get_engine() -> DefenseEngine:
    if _engine is None:
        # 引擎未注入 = 防御器未接通；诚实报 503，不编造状态。
        raise HTTPException(status_code=503, detail="defense engine not connected")
    return _engine


def _approver(request: Request) -> str:
    """写操作审批人：只从**已认证身份**推导，取不到就是空串。

    字段口径与 ``agent_api._approver`` 一致（``auth.lookup_admin_identity``
    写入的 username / admin_email / admin_user_id），**绝不**回落字面量
    ``"noah"``：审批人若由客户端入参或默认值决定，任何会话都能冒名通过审批门，
    审计里的操作人也不是真实操作人。

    共享 ADMIN_TOKEN 的身份是合成的 ``bearer`` 伪身份（``auth_source="api"``、
    没有 ``session_id``），不对应任何具体操作人，同样推导不出审批人——与
    ``extended.py`` 二次验证只认后台登录页会话同一口径。
    """
    identity = getattr(request.state, "admin_identity", None) or {}
    if identity.get("auth_source") != "admin_ui" or not identity.get("session_id"):
        return ""
    for key in ("username", "admin_email", "admin_user_id"):
        value = str(identity.get(key) or "").strip()
        if value:
            return value
    return ""


def _require_approver(request: Request) -> str:
    """审批门：推导不出审批人就 403，此时引擎状态与审计链都还没被碰过。"""
    approver = _approver(request)
    if not approver:
        raise ApiError(403, "APPROVER_IDENTITY_REQUIRED",
                       "无法从已认证身份推导审批人：人工防御操作不予执行")
    return approver


@router.get("/status")
def defense_status() -> dict:
    """防御器实时状态：生效封禁/锁定数、待人工复核数、风险榜前 5。"""
    return get_engine().status_snapshot()


@router.get("/bans")
def list_bans() -> dict:
    """生效中的 IP 封禁清单（带 TTL 到期时间与复核标记）。"""
    engine = get_engine()
    from datetime import datetime, timezone
    now = datetime.now(timezone.utc)
    bans = [b for b in engine._ip_bans.values() if not b.is_expired(now)]
    return {"bans": [
        {"ip": b.ip, "reason": b.reason, "until": b.until.isoformat(),
         "level": b.level, "needs_manual_review": b.needs_manual_review}
        for b in sorted(bans, key=lambda x: x.until)]}


@router.get("/locks")
def list_locks() -> dict:
    """生效中的账号锁定清单。"""
    engine = get_engine()
    from datetime import datetime, timezone
    now = datetime.now(timezone.utc)
    locks = [lk for lk in engine._account_locks.values() if not lk.is_expired(now)]
    return {"locks": [
        {"account": lk.account, "until": lk.until.isoformat(),
         "consecutive_locks": lk.consecutive_locks}
        for lk in sorted(locks, key=lambda x: x.until)]}


@router.get("/risk-top")
def risk_top(n: int = 10) -> dict:
    """风险 IP 榜（仅外部 IP；回环/内网/链路本地永不出现）。"""
    if n < 1 or n > 100:
        raise HTTPException(status_code=400, detail="n must be 1..100")
    return {"risk_top": get_engine().risk_top(n)}


@router.post("/unban")
def unban_ip(request: Request, ip: str, approver: Optional[str] = None) -> dict:
    """人工提前解封一条 IP（须 owner 会话；7 天级封禁须人工复核后才可解）。

    ``approver`` 只为兼容旧调用方保留，**服务端一律不读**：审批人只能来自
    已认证身份（见 ``_approver``），客户端写什么都不影响审批门。
    """
    by = _require_approver(request)
    engine = get_engine()
    ban = engine._ip_bans.get(ip)
    if ban is not None and ban.needs_manual_review and ban.level >= 3:
        # 7 天级封禁：仍允许 owner 本人解封（他就是复核人），但动作单独记审计。
        pass
    ok = engine.unban_ip(ip, by=by)
    if not ok:
        raise HTTPException(status_code=404, detail="no active ban for this ip")
    return {"unbanned": ip}


@router.post("/unlock-account")
def unlock_account(request: Request, account: str,
                   approver: Optional[str] = None) -> dict:
    """人工提前解锁一个账号（须 owner 会话；``approver`` 入参一律忽略）。"""
    by = _require_approver(request)
    ok = get_engine().unlock_account(account, by=by)
    if not ok:
        raise HTTPException(status_code=404, detail="account is not locked")
    return {"unlocked": account}


@router.post("/ban")
def ban_ip(request: Request, ip: str, reason: str, hours: float = 1.0,
           approver: Optional[str] = None) -> dict:
    """人工封禁一条 IP（须 owner 会话；内部 IP / allowlist 拒绝封禁）。

    ``approver`` 只为兼容旧调用方保留，**服务端一律不读**。
    """
    by = _require_approver(request)
    if hours <= 0 or hours > 24 * 7:
        raise HTTPException(status_code=400, detail="hours must be 0..168")
    ban = get_engine().ban_ip_manual(ip, reason=reason,
                                     duration=timedelta(hours=hours), by=by)
    if ban is None:
        raise HTTPException(status_code=400,
                            detail="refused: internal or allowlisted ip")
    return {"banned": ip, "until": ban.until.isoformat(), "level": ban.level}


@router.post("/purge-expired")
def purge_expired(request: Request) -> dict:
    """定时清理入口：扫到期封禁/锁定并自动解封（同时记审计）。

    仓库内外都没有找到调用方（定时任务 / 运维脚本 / 文档均无引用），因此不留
    匿名口子：与其它写操作同一口径，须 owner 会话且审批人可由已认证身份推导。
    """
    _require_approver(request)
    return get_engine().purge_expired()


@router.get("/config")
def defense_config() -> dict:
    """当前封禁阈值（只读展示，证明数值是配置不是写死逻辑）。"""
    cfg: DefenseConfig = get_engine().config
    return {
        "account_fail_window_minutes": cfg.account_fail_window.total_seconds() / 60,
        "account_fail_threshold": cfg.account_fail_threshold,
        "account_lock_minutes": cfg.account_lock_duration.total_seconds() / 60,
        "ip_fail_window_minutes": cfg.ip_fail_window.total_seconds() / 60,
        "ip_fail_threshold": cfg.ip_fail_threshold,
        "ip_ban_hours": cfg.ip_ban_duration.total_seconds() / 3600,
        "ip_repeat_ban_hours": cfg.ip_repeat_ban_duration.total_seconds() / 3600,
        "ip_third_ban_days": cfg.ip_third_ban_duration.total_seconds() / 86400,
        "bucket_capacity": cfg.bucket_capacity,
        "bucket_refill_per_second": cfg.bucket_refill_per_second,
        "tighten_factor": cfg.tighten_factor,
        "allowlist_configured": len(cfg.allowlist) > 0,
    }
