"""Marguerite 超脑 A5/A6 对外路由（evidence_api.py）：只挂本路的路由。

设计依据：design.md §4 A5/A6、§7 Phase 1 第 4–5 步。

- 只用自己的 ``APIRouter``，不 import 其他路的模块（探针/诊断器/
  维护器/防御器/完整性/告警均不在此 import）。
- 依赖（审计日志、归档后端、导出目录）由 ``create_evidence_router()``
  工厂函数注入，不在模块顶层建全局单例、不读环境变量、不碰数据库
  配置——挂载方（后端建 app 处）负责传真实对象。
- 线程注意（实测发现）：Guardian ``AuditLog`` 的 SQLite 连接是单线程的
  （``sqlite3`` 默认 ``check_same_thread=True``），FastAPI 会把同步端点
  放线程池里跑，直接共用一个 ``AuditLog`` 实例会报
  ``ProgrammingError``。因此本路由优先接受 ``audit_log_factory``
  （每次调用返回一个新 ``AuditLog``，如 ``lambda: AuditLog(path)``），
  每个请求取新实例；只传 ``audit_log`` 时退回共用实例（仅适合同线程
  调用，如 CLI 或单线程挂载），不建议生产挂载用。
- 认证不在本路由里自造：本模块不校验 token、不发邮件、不调外部服务。
  告警回调只收进内存列表并返回“已记录”，真正的告警通道归 A8。
- 鉴权（2026-12-14 收紧）：挂载处此前**没有**补 owner 鉴权，匿名可读事件包
  与保留期策略、写端点还能往磁盘导出事件包。所以本路由自带
  ``require_roles("owner")``（与 alerts_api / agent_api 的 owner-only 端点同一
  口径，不另发明一套）：匿名一律 401/403，扩展 token 进不来——扩展改用
  ``GET /api/superbrain/evidence/snapshot``（``owner_or_extension``）。
"""

from __future__ import annotations

from pathlib import Path
from typing import Any, Callable, Optional

from fastapi import APIRouter, Depends
from pydantic import BaseModel, Field

from ..auth import require_roles
from .incident import build_incident_package, export_incident_package, verify_incident_package
from .retention import HOT_RETENTION_DAYS, RetentionPolicy, verify_chain_task

__all__ = ["create_evidence_router"]


class ExportRequest(BaseModel):
    """导出事件包请求：只筛 run_id / actor / 条数，不接受任意 SQL 与路径。"""

    incident_id: str = Field(min_length=1)
    title: str = Field(default="事件包", min_length=1)
    run_id: Optional[str] = None
    actor: Optional[str] = None
    limit: int = Field(default=100, ge=1, le=1000)


def create_evidence_router(*, audit_log=None,
                           audit_log_factory: Optional[Callable[[], Any]] = None,
                           export_root: str | Path,
                           retention_policy: Optional[RetentionPolicy] = None,
                           alert_sink: Optional[Callable[[dict], None]] = None
                           ) -> APIRouter:
    """建本路路由。``audit_log`` 是 Guardian AuditLog（有 list/verify）；
    生产挂载优先传 ``audit_log_factory``（每次调用返回新 AuditLog，见模块
    docstring 的线程注意）；两者至少传一个。``export_root`` 是事件包落盘
    根目录（服务器本地）；``alert_sink`` 是链校验失败时的告警回调，
    不传则只记录、不外发。"""
    if audit_log is None and audit_log_factory is None:
        raise ValueError("须传 audit_log 或 audit_log_factory 其中之一")
    if audit_log_factory is None:
        _shared = audit_log

        def audit_log_factory() -> Any:  # noqa: F811
            return _shared

    policy = retention_policy or RetentionPolicy()
    alerts: list[dict] = []

    def _alert(payload: dict) -> None:
        alerts.append(payload)
        if alert_sink is not None:
            alert_sink(payload)

    router = APIRouter(prefix="/api/superbrain/evidence",
                       tags=["superbrain-evidence"],
                       dependencies=[Depends(require_roles("owner"))])

    @router.get("/chain/verify")
    def verify_chain() -> dict:
        """哈希链校验：返回通过与否与首个断裂位置（Guardian verify_chain）。"""
        ok, broken_at = audit_log_factory().verify()
        return {"ok": ok, "broken_at": broken_at}

    @router.post("/incidents/export")
    def export_incident(req: ExportRequest) -> dict:
        """一键导出事件包：按 run_id/actor 筛审计事件，打包写盘。"""
        log = audit_log_factory()
        events = log.list(actor=req.actor, limit=req.limit)
        if req.run_id:
            events = [e for e in events if e.run_id == req.run_id]
        chain_ok, broken_at = log.verify()
        package = build_incident_package(
            events, incident_id=req.incident_id, title=req.title,
            chain_ok=chain_ok, broken_at=broken_at)
        result = export_incident_package(
            package, Path(export_root) / req.incident_id)
        return {**result, "chain_ok": chain_ok, "broken_at": broken_at}

    @router.get("/incidents/{incident_id}/verify")
    def verify_incident(incident_id: str) -> dict:
        """校验磁盘上的事件包是否被改过。"""
        return verify_incident_package(Path(export_root) / incident_id)

    @router.get("/retention/policy")
    def retention_policy() -> dict:
        """保留期策略：热数据天数（Noah 已定 180 天）与冷归档前缀。"""
        return {"hot_days": policy.hot_days,
                "hot_days_default": HOT_RETENTION_DAYS,
                "cold_archive_prefix": policy.cold_archive_prefix,
                "cold_archive_location": "server-local"}

    @router.post("/retention/verify-chain-task")
    def run_verify_chain_task() -> dict:
        """定期链校验任务的手动触发口：跑 verify_chain，断裂即告警。"""
        result = verify_chain_task(audit_log_factory(), alert=_alert)
        return {**result, "alerts_recorded": len(alerts)}

    return router
