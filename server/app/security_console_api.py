"""安防指挥台只读聚合 API（超脑改进 · 批次 A）。

设计边界（与 app/ops_api.py 一致）：
- 只读聚合本地真实数据（审计表 / guardian 静态模型），不执行任意命令、不扫描外部目标；
- 仅 owner 角色可访问，不读取、不回显任何密钥或环境变量值；
- 未接通的动态能力诚实标注，不伪造数据。
借鉴：AiScan-N 态势感知/登录风险 IP、Active-Defense-Tracing-Tool 恶意 IP 日报、
ai_security_guide 的模型外授权与执行检查、guardian/security_ops.py 的 SOC/Runbook 模型。
"""
from __future__ import annotations

from contextlib import closing
from dataclasses import asdict
from datetime import datetime, timedelta, timezone
import sqlite3

from fastapi import APIRouter, Depends, Request

from .auth import require_roles
from .db import connect

router = APIRouter()

# 只允许聚合这些已知审计表；表名来自常量白名单且经 sqlite_master 校验后才进 SQL，
# 不接受任何用户可控表名。
_AUDIT_TABLES: tuple[str, ...] = (
    "admin_audit", "mcp_key_audit", "mt_audit_log",
    "gw_audit", "sf_audit", "asset_access_audit", "mtq_reuse_audit",
)
_TIME_COLUMN = {
    "admin_audit": "at", "asset_access_audit": "at",
    "mcp_key_audit": "created_at_ms", "mt_audit_log": "created_at_ms",
    "mtq_reuse_audit": "recorded_at_ms", "gw_audit": "created_at_ms",
    "sf_audit": "created_at_ms",
}
_TZ = timezone(timedelta(hours=8))


def _now_iso() -> str:
    return datetime.now(_TZ).isoformat(timespec="seconds")


def _window_start(hours: int) -> tuple[str, int]:
    start = datetime.now(_TZ) - timedelta(hours=hours)
    return start.isoformat(timespec="seconds"), int(start.timestamp() * 1000)


def _db(request: Request) -> sqlite3.Connection:
    return connect(request.app.state.settings.database_url)


@router.get("/api/admin/security-console/overview")
def security_overview(request: Request, _: dict = Depends(require_roles("owner"))) -> dict:
    """安防态势总览：7 张审计表规模与 24h 增量、管理面拒绝 Top IP、动作分布。
    只做本地 SELECT 聚合；表缺失或字段异常一律诚实返回 0/空列表。
    """
    iso_start, ms_start = _window_start(24)
    tables: list[dict] = []
    actions: dict[str, int] = {}
    risk_ips: list[dict] = []
    denied_24h = 0
    with closing(_db(request)) as connection:
        connection.row_factory = sqlite3.Row
        existing = {r[0] for r in connection.execute(
            "SELECT name FROM sqlite_master WHERE type='table'"
        ).fetchall()}
        for name in _AUDIT_TABLES:
            if name not in existing:
                tables.append({"table": name, "total": 0, "recent_24h": 0, "status": "missing"})
                continue
            col = _TIME_COLUMN[name]
            try:
                total = connection.execute("SELECT COUNT(*) FROM " + name).fetchone()[0]
                marker = ms_start if col.endswith("_ms") else iso_start
                recent = connection.execute(
                    "SELECT COUNT(*) FROM " + name + " WHERE " + col + " >= ?", (marker,)
                ).fetchone()[0]
                tables.append({"table": name, "total": total, "recent_24h": recent, "status": "ok"})
            except sqlite3.Error:
                tables.append({"table": name, "total": 0, "recent_24h": 0, "status": "unreadable"})
        try:
            for r in connection.execute(
                "SELECT action, COUNT(*) AS n FROM admin_audit GROUP BY action"
            ).fetchall():
                actions[r["action"]] = r["n"]
            for r in connection.execute(
                "SELECT ip, COUNT(*) AS n, MAX(at) AS last_at FROM admin_audit "
                "WHERE result IN ('denied','locked','blocked') AND ip != '' "
                "GROUP BY ip ORDER BY n DESC LIMIT 10"
            ).fetchall():
                risk_ips.append({"ip": r["ip"], "hits": r["n"], "last_at": r["last_at"]})
            denied_24h = connection.execute(
                "SELECT COUNT(*) FROM admin_audit "
                "WHERE result IN ('denied','locked','blocked') AND at >= ?", (iso_start,)
            ).fetchone()[0]
        except sqlite3.Error:
            pass
    return {
        "at": _now_iso(),
        "window_hours": 24,
        "denied_24h": denied_24h,
        "tables": tables,
        "action_distribution": actions,
        "risk_ips": risk_ips,
        "capabilities": {
            "automated_pentest": "未接通（需书面授权，不在本服务器开放）",
            "deception_honeypot": "未接通（仅理念借鉴）",
            "external_osint": "未接通（不外发目标信息）",
            "active_blocking": "未接通（SOC 规则默认 log_only）",
        },
    }


@router.get("/api/admin/security-console/runbooks")
def security_runbooks(_: dict = Depends(require_roles("owner"))) -> dict:
    """危机运行手册：复用 guardian/security_ops.py 的 C-1~C-7 Runbook 静态定义，
    只展示前 30 分钟首查、升级条件与缓解口径，不触发任何执行。
    """
    from .guardian import security_ops
    books = security_ops.build_all_runbooks()
    crisis_types = getattr(security_ops, "CRISIS_TYPES", ())
    return {
        "crisis_types": list(crisis_types),
        "total": len(books),
        "runbooks": [asdict(books[cid]) for cid in sorted(books)],
    }


@router.get("/api/admin/security-console/soc-rules")
def security_soc_rules(_: dict = Depends(require_roles("owner"))) -> dict:
    """SOC 规则姿态：只读展示 guardian/security_ops.py 已有模型的口径与约束，
    不实例化假规则、不启用任何主动响应。
    """
    from .guardian.security_ops import (
        AlertSeverity, BackupPolicy, ESCALATION_MINUTES, RestoreTest,
        SocRule, SocRuleMode, dedupe_alerts,
    )
    policy = BackupPolicy()
    return {
        "modes": [m.value for m in SocRuleMode],
        "severities": [s.value for s in AlertSeverity],
        "escalation_minutes": ESCALATION_MINUTES,
        "default_mode": SocRuleMode.LOG_ONLY.value,
        "enforce_policy": (SocRule.can_enforce.__doc__ or "").strip(),
        "soc_rule_doc": (SocRule.__doc__ or "").strip(),
        "alert_dedupe_doc": (dedupe_alerts.__doc__ or "").strip(),
        "backup_policy": {
            "copies": policy.copies,
            "media_kinds": policy.media_kinds,
            "offsite_copies": policy.offsite_copies,
            "offline_copies": policy.offline_copies,
            "max_errors": policy.max_errors,
        },
        "backup_policy_doc": (BackupPolicy.__doc__ or "").strip(),
        "restore_test_doc": (RestoreTest.__doc__ or "").strip(),
        "active_response": False,
        "note": "主动响应默认关闭；新规则先 LOG_ONLY 跑基线，出阈值后经人工评审方可 ENFORCE。",
    }


@router.get("/api/admin/security-console/agents")
def security_agents(_: dict = Depends(require_roles("owner"))) -> dict:
    """智能体名册：复用 guardian/agents.roster_summary() 的静态定义；
    动态状态/成本/失败日志字段按原实现诚实标注『未接通』，不在此伪造。
    """
    from .guardian.agents import roster_summary
    roster = roster_summary()
    return {"agents": roster, "total": len(roster), "dynamic_status": "未接通"}
