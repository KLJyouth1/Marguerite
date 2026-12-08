"""平台运维子智能体接线（超脑 Phase 1，设计稿 §2/§7 Phase 1）。

验收要求：9 子智能体至少安全/运维两路接通真实数据源，其余继续
诚实标“未接通”。本路只接通平台运维（agent-platform）一路：
它的状态必须来自 A1 探针 + A3 维护器的真实检查数据；没有跑过
任何检查时，平台运维也标“未接通”，不伪装。

安全守护（agent-security）由 A4 防御器那一路接通，不在本文件里
冒充已接通；其余 7 个继续标“未接通”。
"""

from __future__ import annotations

from typing import Optional

from .watchdog import DOWN, DEGRADED, OK

PLATFORM_AGENT_ID = "agent-platform"
# 其余 8 个子智能体的 id（与 guardian/agents.py 的 AGENTS 一致）：
# 安全守护由 A4 路接通，本文件不碰它的状态。
OTHER_AGENT_IDS = (
    "agent-daily-ops", "agent-media-ops", "agent-opinion", "agent-risk",
    "agent-finance", "agent-user", "agent-eco", "agent-security",
)


def platform_ops_status(store: Optional[dict]) -> dict:
    """平台运维状态（真实数据驱动）：

    - store 为空 / 从未跑过探针 → {"status": "未接通", ...}
    - 最近一轮 overall OK → 已接通；DEGRADED → 已接通（降级）；
      DOWN → 已接通（异常），并附 down/degraded 探针名作证据。
    """
    if not store:
        return {"id": PLATFORM_AGENT_ID, "status": "未接通",
                "detail": "探针尚未跑过：无真实检查数据",
                "evidence": None}
    timeline = store.get("timeline")
    summary = timeline.summary() if timeline is not None else None
    if summary is None or summary.get("status") == "未接通":
        return {"id": PLATFORM_AGENT_ID, "status": "未接通",
                "detail": "探针尚未跑过：无真实检查数据",
                "evidence": None}
    overall = summary.get("overall")
    evidence = {
        "checked_at": summary.get("checked_at"),
        "overall": overall,
        "counts": summary.get("counts", {}),
        "down": summary.get("down", []),
        "degraded": summary.get("degraded", []),
        "backup_policy": (store.get("maintenance") or {}).get("backup_policy"),
        "last_restore_drill": (store.get("maintenance") or {}).get("last_restore_drill"),
    }
    if overall == DOWN:
        return {"id": PLATFORM_AGENT_ID, "status": "已接通（异常）",
                "detail": f"探针 DOWN：{', '.join(summary.get('down', [])) or '未知'}",
                "evidence": evidence}
    if overall == DEGRADED:
        return {"id": PLATFORM_AGENT_ID, "status": "已接通（降级）",
                "detail": f"探针 DEGRADED：{', '.join(summary.get('degraded', [])) or '未知'}",
                "evidence": evidence}
    if overall == OK:
        return {"id": PLATFORM_AGENT_ID, "status": "已接通",
                "detail": "最近一轮探针全部 OK",
                "evidence": evidence}
    return {"id": PLATFORM_AGENT_ID, "status": "未接通",
            "detail": "探针数据格式异常：不采信", "evidence": evidence}


def roster_with_live_status(store: Optional[dict]) -> list[dict]:
    """九子智能体名册：静态定义复用 guardian/agents.py 的
    roster_summary()；平台运维一条换成真实状态，其余 8 条保持
    roster_summary() 的“未接通”（含安全守护——由 A4 路接通）。"""
    try:
        from ..guardian.agents import roster_summary
        roster = roster_summary()
    except Exception:  # noqa: BLE001 - 骨架/单测环境无 guardian 时的诚实降级
        roster = [{"id": PLATFORM_AGENT_ID, "name": "平台运维",
                   "duty": "备份恢复、部署、值班与升级、状态页、官网静态站与 relay 的运行状态监测",
                   "governance_line": "服务中断 C-5",
                   "highest_risk_action": "部署回滚、停服",
                   "tools": ["backup-execute-append-only", "deploy-execute-after-approval",
                             "status-read", "alert-read"],
                   "tools_excluded": ["删备份工具", "不停机改生产配置工具"],
                   "status": "未接通", "cost": "未接通", "failure_log": "未接通"}]
        roster += [{"id": aid, "name": aid, "duty": "", "governance_line": "",
                    "highest_risk_action": "", "tools": [], "tools_excluded": [],
                    "status": "未接通", "cost": "未接通",
                    "failure_log": "未接通"} for aid in OTHER_AGENT_IDS]
    live = platform_ops_status(store)
    for entry in roster:
        if entry.get("id") == PLATFORM_AGENT_ID:
            entry["status"] = live["status"]
            entry["detail"] = live["detail"]
            entry["evidence"] = live["evidence"]
    return roster


def build_watchdog_task_sheet(*, goal: str = "每分钟健康检查：首页、关键接口、"
                              "网关、密钥库、SMTP、证书、磁盘/内存、systemd",
                              supervisor=None) -> dict:
    """探针派发的 TaskSheet 四要素（复用 orchestrator.TaskSheet 语义）：
    目标/输出格式/工具与来源/边界缺一不可，缺要素不得派发。
    返回 TaskSheet 对象（supervisor 可直接 dispatch）；orchestrator
    不可导入时返回同结构 dict 并标明来源。"""
    fields = {
        "goal": goal,
        "output_format": "ProbeResult 列表：每项 name + OK/DEGRADED/DOWN + "
                         "状态码/耗时/错误摘要；写入健康时间线",
        "tools_and_sources": "watchdog.probe_*（只读检查）；不读密钥明文，"
                             "不写业务数据，不发告警",
        "boundary": "只检查、不修复；DOWN/DEGRADED 只记时间线与待决，"
                    "修复走 A3/A4 与审批流；探针本身抛错只记该探针 DOWN",
        "assignee": PLATFORM_AGENT_ID,
    }
    if supervisor is not None:
        try:
            return supervisor.create_task_sheet(**fields)
        except Exception:  # noqa: BLE001 - 派发失败时调用方按“未派发”处理
            pass
    try:
        from ..guardian.orchestrator import TaskSheet
        import uuid
        sheet = TaskSheet(id=f"ts-{uuid.uuid4().hex[:12]}", artifact=None,
                          budget=None, **fields)
        from ..guardian.orchestrator import validate_task_sheet
        missing = validate_task_sheet(sheet)
        if missing:
            raise ValueError(f"任务单缺要素，不得派发：{', '.join(missing)}")
        return sheet
    except Exception:  # noqa: BLE001
        return {"task_sheet": fields, "source": "fallback（orchestrator 未导入）",
                "note": "未接通 orchestrator：四要素齐全，待部署后走 Supervisor 派发"}
