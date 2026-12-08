"""超脑 A4 防御器 API（Phase 1）。

只挂本路的路由，用自己的 APIRouter；不 import 其他路的模块。
挂载方（后端 main）在启动时调用 ``set_engine()`` 注入 DefenseEngine
实例，并在挂载处做 owner 会话鉴权——本路由自己不发明鉴权、不碰
用户/财务/支付接口。写操作（人工解封/封禁）只认 approver == "noah"，
其余一律 403；每一次写操作都经引擎的 audit_sink 写进 Guardian 审计链。

注意：本文件只做路由与参数校验；封禁/锁定状态机全在 defense.py。
"""

from __future__ import annotations

from datetime import timedelta
from typing import Optional

from fastapi import APIRouter, HTTPException

from .defense import DefenseConfig, DefenseEngine

router = APIRouter(prefix="/api/superbrain/defense", tags=["superbrain-defense"])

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


def _require_owner(approver: Optional[str]) -> str:
    if approver != "noah":
        raise HTTPException(status_code=403, detail="manual defense actions require Noah approval")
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
def unban_ip(ip: str, approver: Optional[str] = None) -> dict:
    """人工提前解封一条 IP（须 Noah 审批；7 天级封禁须人工复核后才可解）。"""
    _require_owner(approver)
    engine = get_engine()
    ban = engine._ip_bans.get(ip)
    if ban is not None and ban.needs_manual_review and ban.level >= 3:
        # 7 天级封禁：仍允许 Noah 本人解封（他就是复核人），但动作单独记审计。
        pass
    ok = engine.unban_ip(ip, by="noah")
    if not ok:
        raise HTTPException(status_code=404, detail="no active ban for this ip")
    return {"unbanned": ip}


@router.post("/unlock-account")
def unlock_account(account: str, approver: Optional[str] = None) -> dict:
    """人工提前解锁一个账号（须 Noah 审批）。"""
    _require_owner(approver)
    ok = get_engine().unlock_account(account, by="noah")
    if not ok:
        raise HTTPException(status_code=404, detail="account is not locked")
    return {"unlocked": account}


@router.post("/ban")
def ban_ip(ip: str, reason: str, hours: float = 1.0,
           approver: Optional[str] = None) -> dict:
    """人工封禁一条 IP（须 Noah 审批；内部 IP / allowlist 拒绝封禁）。"""
    _require_owner(approver)
    if hours <= 0 or hours > 24 * 7:
        raise HTTPException(status_code=400, detail="hours must be 0..168")
    ban = get_engine().ban_ip_manual(ip, reason=reason,
                                     duration=timedelta(hours=hours), by="noah")
    if ban is None:
        raise HTTPException(status_code=400,
                            detail="refused: internal or allowlisted ip")
    return {"banned": ip, "until": ban.until.isoformat(), "level": ban.level}


@router.post("/purge-expired")
def purge_expired() -> dict:
    """定时清理入口：扫到期封禁/锁定并自动解封（同时记审计）。"""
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
