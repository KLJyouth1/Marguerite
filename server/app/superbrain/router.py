"""超脑 Phase 1 路由（只挂本路的路由）。

挂载：
- ``router``：/api/superbrain/*（健康、诊断、维护、完整性、子智能体名册）
- ``version_router``：GET /api/version（commit SHA + 构建时间）

规则：
- 只用自己的 APIRouter；不 import 其他路的模块（它们在并行写，
  互相 import 会在合并时炸掉）。
- 读接口（健康/完整性/名册/版本）用 require_admin（管理台 owner
  会话）；诊断与维护计划是只读/只出计划，也走同一鉴权；清理与
  重启执行除鉴权外还须 approved_by="noah"（见 maintenance.py）。
- 没有跑过探针 / 没有清单 / 没有接线时，如实返回“未接通”，
  绝不编造状态。
"""

from __future__ import annotations

from typing import Optional

from fastapi import APIRouter, Depends, HTTPException, Request
from pydantic import BaseModel, Field

from .agents_wiring import roster_with_live_status
from .diagnose import diagnose
from .integrity import verify_deployment, version_info
from .maintenance import (
    ApprovalRequired,
    UnsafePath,
    execute_cleanup,
    plan_cleanup,
    plan_restart,
)
from .watchdog import HealthTimeline, Watchdog

try:
    from ..auth import require_admin
except Exception:  # noqa: BLE001 - 骨架/单测环境无 auth 时的诚实降级
    def require_admin(request: Request):  # type: ignore[no-redef]
        raise HTTPException(status_code=503, detail="鉴权模块未接通")

try:
    from ..errors import ApiError
except Exception:  # noqa: BLE001
    ApiError = None  # type: ignore[assignment]

router = APIRouter(prefix="/api/superbrain", tags=["superbrain"])
version_router = APIRouter(tags=["superbrain-version"])


def get_store(request: Request) -> dict:
    """超脑运行时状态（app.state.superbrain）：接线方在 create_app 里
    初始化（见 INTEGRATION.md）。未接线 → 空 dict，各接口如实报未接通。"""
    state = getattr(getattr(request, "app", None), "state", None)
    store = getattr(state, "superbrain", None) if state is not None else None
    return store if isinstance(store, dict) else {}


def _timeline(store: dict) -> Optional[HealthTimeline]:
    timeline = store.get("timeline")
    return timeline if isinstance(timeline, HealthTimeline) else None


# -- 健康（A1） -----------------------------------------------------------------

@router.get("/health")
def superbrain_health(request: Request, _: dict = Depends(require_admin)):
    """最近一轮探针摘要；从未跑过 → status "未接通"。"""
    store = get_store(request)
    timeline = _timeline(store)
    if timeline is None:
        return {"status": "未接通", "overall": None, "checked_at": None,
                "counts": {}, "down": [], "degraded": [],
                "note": "探针尚未接线或尚未跑过"}
    return timeline.summary()


@router.post("/health/run")
def superbrain_health_run(request: Request, _: dict = Depends(require_admin)):
    """立即跑一轮探针（管理台“立即检查”按钮用）。watchdog 未接线
    → 503，不伪造一轮结果。"""
    store = get_store(request)
    watchdog = store.get("watchdog")
    if not isinstance(watchdog, Watchdog):
        raise HTTPException(status_code=503, detail="探针未接线：watchdog 未初始化")
    results = watchdog.run_once()
    return {"overall": watchdog.timeline.summary().get("overall"),
            "results": [r.to_dict() for r in results]}


# -- 诊断（A2，只读） ------------------------------------------------------------

class DiagnoseInput(BaseModel):
    error_text: str = ""
    code: str = ""
    log_lines: list[str] = Field(default_factory=list)
    trace_id: str = ""
    timestamp: str = ""


@router.post("/diagnose")
def superbrain_diagnose(payload: DiagnoseInput, _: dict = Depends(require_admin)):
    """规则诊断（只读，不调模型，不修东西）。无证据即“未确诊”。"""
    return diagnose(error_text=payload.error_text, code=payload.code,
                    log_lines=payload.log_lines, trace_id=payload.trace_id,
                    timestamp=payload.timestamp).to_dict()


# -- 维护（A3） -------------------------------------------------------------------

@router.get("/maintenance/status")
def superbrain_maintenance_status(request: Request, _: dict = Depends(require_admin)):
    """维护状态：磁盘水位、证书档位、备份口径、上次恢复演练。
    接线方未写入 maintenance 段 → “未接通”。"""
    store = get_store(request)
    maintenance = store.get("maintenance")
    if not isinstance(maintenance, dict) or not maintenance:
        return {"status": "未接通",
                "note": "维护器尚未跑过：无真实检查数据"}
    return {"status": "已接通", **maintenance}


class CleanupInput(BaseModel):
    directory: str
    older_than_days: float = 7.0
    approved_by: str = ""


@router.post("/maintenance/cleanup-plan")
def superbrain_cleanup_plan(payload: CleanupInput, _: dict = Depends(require_admin)):
    """清理计划：只列候选，不删（不须审批也能看计划）。"""
    try:
        plan = plan_cleanup(payload.directory, older_than_days=payload.older_than_days)
    except UnsafePath as exc:
        raise HTTPException(status_code=403, detail=str(exc)) from exc
    return {"directory": plan.directory, "candidates": plan.candidates,
            "total_bytes": plan.total_bytes, "note": plan.note}


@router.post("/maintenance/cleanup")
def superbrain_cleanup(payload: CleanupInput, _: dict = Depends(require_admin)):
    """执行清理：须 approved_by="noah"（或维护窗口内，见接线）。
    未批准 → 403 APPROVAL_REQUIRED，不执行。"""
    try:
        plan = plan_cleanup(payload.directory, older_than_days=payload.older_than_days)
        return execute_cleanup(plan, approved_by=payload.approved_by)
    except ApprovalRequired as exc:
        raise HTTPException(status_code=403, detail=f"APPROVAL_REQUIRED：{exc}") from exc
    except UnsafePath as exc:
        raise HTTPException(status_code=403, detail=str(exc)) from exc


class RestartInput(BaseModel):
    unit: str = "marguerite"
    approved_by: str = ""


@router.post("/maintenance/restart-plan")
def superbrain_restart_plan(payload: RestartInput, _: dict = Depends(require_admin)):
    """重启方案：只出方案描述，不执行；执行须 Noah 审批后由运维完成。"""
    try:
        plan = plan_restart(payload.unit, approved_by=payload.approved_by)
    except ApprovalRequired as exc:
        raise HTTPException(status_code=403, detail=f"APPROVAL_REQUIRED：{exc}") from exc
    return {"unit": plan.unit, "command": plan.command,
            "requires_approval": plan.requires_approval,
            "rollback": plan.rollback,
            "note": "本接口只出方案，不执行重启"}


# -- 完整性（A7） -----------------------------------------------------------------

@router.get("/integrity/status")
def superbrain_integrity_status(request: Request, _: dict = Depends(require_admin)):
    """部署比对状态：无清单 → “未接通”；有差异 → 只告警（modified/
    added/removed 列表），不自动回滚。"""
    store = get_store(request)
    manifest_path = store.get("manifest_path")
    root = store.get("root")
    if not manifest_path or not root:
        return {"status": "未接通", "clean": None,
                "reason": "完整性检查未接线：未配置清单路径或仓库根目录"}
    return verify_deployment(root, manifest_path)


# -- 子智能体名册（平台运维接通真实数据，其余“未接通”） --------------------------

@router.get("/agents")
def superbrain_agents(request: Request, _: dict = Depends(require_admin)):
    return roster_with_live_status(get_store(request))


# -- 版本（A7，/api/version） ------------------------------------------------------

@version_router.get("/api/version")
def api_version(request: Request):
    """公开版本端点：commit SHA + 构建时间 + 版本号。没有的字段写
    unknown/None，绝不编造。无密钥、无鉴权信息。"""
    store = get_store(request)
    root = store.get("root")
    return version_info(root=root)
