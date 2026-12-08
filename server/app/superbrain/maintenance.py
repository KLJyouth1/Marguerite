"""A3 维护器（超脑 Phase 1，设计稿 §4 A3）。

日志轮转与压缩、临时文件清理（只清明确的临时目录）、磁盘水位告警、
Let's Encrypt 到期检查（30/14/7 天三档）、SQLite 备份与恢复演练
（复用 guardian/security_ops.py 的 BackupPolicy/RestoreTest）、
依赖安全公告（只提醒，不自动升级）。

审批门（设计稿 §6）：
- 清理与重启走审批：plan_* 只出计划、不执行；执行函数要求调用方
  传入 ``approved_by="noah"``（或预批准维护窗口内的窗口凭证），
  否则抛 ``ApprovalRequired``，不执行。
- 维护窗口：默认每天 04:00 低峰（可配置）；窗口外必须审批。
- 绝不碰用户数据：清理只允许白名单内的临时目录；路径不在白名单
  或含 ``..``/符号链接逃逸 → 拒绝。
"""

from __future__ import annotations

import gzip
import os
import shutil
from dataclasses import dataclass, field
from datetime import datetime, time as dtime, timezone
from pathlib import Path
from typing import Optional

# -- 阈值（与 watchdog 同一口径） ---------------------------------------------

DISK_WARN_PCT = 80.0
DISK_CRITICAL_PCT = 95.0
# 证书三档提醒（天）：30 / 14 / 7。
CERT_TIERS = (30, 14, 7)
# 默认维护窗口：每天 04:00–04:30（低峰）。
DEFAULT_WINDOW_START = dtime(4, 0)
DEFAULT_WINDOW_END = dtime(4, 30)


class ApprovalRequired(ValueError):
    """清理/重启未获批准：调用方须先走 §6 审批门。"""


class UnsafePath(ValueError):
    """清理路径不在白名单，或疑似逃逸：拒绝执行。"""


# -- 日志轮转 -------------------------------------------------------------------

@dataclass(frozen=True)
class RotationAction:
    path: str
    action: str  # rotate / compress / keep / skip
    reason: str
    size_bytes: int = 0


def plan_rotation(files: list[dict], *, max_bytes: int,
                  keep: int = 5) -> list[RotationAction]:
    """轮转计划（纯函数）：按大小与序号决定 rotate/compress/keep。
    ``files`` 每项 ``{"path": str, "size_bytes": int, "index": int}``
    （index 0 为当前日志）。超 max_bytes 才 rotate；已轮转的旧文件
    压缩；超过 keep 份的旧文件标记删除候选（只标记，不删）。"""
    actions: list[RotationAction] = []
    for item in sorted(files, key=lambda f: f.get("index", 0)):
        path = str(item.get("path", ""))
        size = int(item.get("size_bytes", 0))
        index = int(item.get("index", 0))
        if index == 0:
            if size >= max_bytes:
                actions.append(RotationAction(path, "rotate",
                                              f"当前日志 {size} 字节 ≥ 上限 {max_bytes}",
                                              size))
            else:
                actions.append(RotationAction(path, "keep", "未达轮转上限", size))
        elif index <= keep:
            if path.endswith(".gz"):
                actions.append(RotationAction(path, "keep", "已压缩归档", size))
            else:
                actions.append(RotationAction(path, "compress", "旧日志压缩归档", size))
        else:
            actions.append(RotationAction(path, "skip",
                                          f"超出保留份数 {keep}：删除候选（须审批）", size))
    return actions


def rotate_log(path: str | Path, *, keep: int = 5) -> dict:
    """执行一次日志轮转（当前日志 → .1，旧 .N → .N+1，超 keep 的删，
    .1 压成 .gz）。只操作调用方给定的这一条日志链，不扫目录。"""
    target = Path(path)
    if not target.is_file():
        return {"rotated": False, "reason": "日志文件不存在"}
    for index in range(keep, 0, -1):
        src = target.with_name(f"{target.name}.{index}")
        gz = target.with_name(f"{target.name}.{index}.gz")
        if gz.is_file():
            if index >= keep:
                gz.unlink()
            else:
                gz.rename(target.with_name(f"{target.name}.{index + 1}.gz"))
        elif src.is_file():
            if index >= keep:
                src.unlink()
            else:
                src.rename(target.with_name(f"{target.name}.{index + 1}"))
    rotated = target.with_name(f"{target.name}.1")
    shutil.move(str(target), str(rotated))
    target.touch()
    with open(rotated, "rb") as src, gzip.open(str(rotated) + ".gz", "wb") as dst:
        shutil.copyfileobj(src, dst)
    rotated.unlink()
    return {"rotated": True, "archived": str(rotated) + ".gz", "kept": keep}


# -- 临时清理（白名单 + 审批） --------------------------------------------------

# 明确临时目录白名单：只清这些。用户数据目录、数据库目录、上传目录、
# 仓库目录一律不在白名单里；部署方按实际路径在接线时覆盖本表，
# 覆盖时仍须逐项写清“为什么这是临时目录”。
DEFAULT_TEMP_DIRS: tuple[str, ...] = (
    "/tmp/marguerite-cache",
    "/tmp/marguerite-upload-tmp",
    "/opt/marguerite-server/logs/tmp",
)


def is_allowed_temp_dir(path: str | Path, allowed: tuple[str, ...] = DEFAULT_TEMP_DIRS) -> bool:
    """路径是否在临时目录白名单内：解析符号链接后比对，防 ``..`` 逃逸。"""
    try:
        resolved = Path(path).resolve()
    except (OSError, RuntimeError):
        return False
    for base in allowed:
        try:
            base_resolved = Path(base).resolve()
        except (OSError, RuntimeError):
            continue
        if resolved == base_resolved or base_resolved in resolved.parents:
            return True
    return False


@dataclass(frozen=True)
class CleanupPlan:
    directory: str
    candidates: list[dict]  # {"path", "size_bytes", "age_days"}
    total_bytes: int
    note: str


def plan_cleanup(directory: str | Path, *, older_than_days: float = 7.0,
                 allowed: tuple[str, ...] = DEFAULT_TEMP_DIRS,
                 now: Optional[datetime] = None) -> CleanupPlan:
    """清理计划（只列候选，不删）：列出白名单目录下早于 older_than_days
    的文件。目录不在白名单 → 抛 UnsafePath。"""
    if not is_allowed_temp_dir(directory, allowed):
        raise UnsafePath(f"不在临时目录白名单内，拒绝清理：{directory}")
    root = Path(directory)
    moment = now or datetime.now(timezone.utc)
    candidates: list[dict] = []
    total = 0
    if root.is_dir():
        for item in sorted(root.rglob("*")):
            if not item.is_file() or item.is_symlink():
                continue
            age_days = (moment.timestamp() - item.stat().st_mtime) / 86400.0
            if age_days >= older_than_days:
                size = item.stat().st_size
                candidates.append({"path": str(item), "size_bytes": size,
                                   "age_days": round(age_days, 1)})
                total += size
    return CleanupPlan(directory=str(root), candidates=candidates,
                       total_bytes=total,
                       note=f"{len(candidates)} 个候选文件，共 {total} 字节；"
                            "执行须 Noah 审批（或预批准维护窗口内）")


def execute_cleanup(plan: CleanupPlan, *, approved_by: str = "",
                    in_maintenance_window: bool = False,
                    allowed: tuple[str, ...] = DEFAULT_TEMP_DIRS) -> dict:
    """执行清理：须 Noah 审批，或在预批准维护窗口内；否则抛 ApprovalRequired。
    只删计划里列出的候选文件，删前逐个再验白名单。"""
    if approved_by != "noah" and not in_maintenance_window:
        raise ApprovalRequired("临时清理须 Noah 审批，或在预批准维护窗口内执行")
    if not is_allowed_temp_dir(plan.directory, allowed):
        raise UnsafePath(f"不在临时目录白名单内，拒绝清理：{plan.directory}")
    deleted: list[str] = []
    freed = 0
    for item in plan.candidates:
        target = Path(item["path"])
        if not is_allowed_temp_dir(target, allowed) or not target.is_file():
            continue
        size = target.stat().st_size
        target.unlink()
        deleted.append(item["path"])
        freed += size
    return {"deleted": deleted, "freed_bytes": freed,
            "approved_by": approved_by or "maintenance_window"}


# -- 磁盘水位与证书 -------------------------------------------------------------

def disk_alert(used_pct: float) -> Optional[dict]:
    """磁盘水位告警：<80 无事；80–94 警告；>=95 严重（与 watchdog 同口径）。
    返回 None 表示无告警，不伪造“一切正常”的事件。"""
    if used_pct >= DISK_CRITICAL_PCT:
        return {"level": "critical", "used_pct": used_pct,
                "message": f"磁盘已用 {used_pct:.1f}%：立即走应急清理预案",
                "action": "emergency_cleanup_plan"}
    if used_pct >= DISK_WARN_PCT:
        return {"level": "warning", "used_pct": used_pct,
                "message": f"磁盘已用 {used_pct:.1f}%：安排清理",
                "action": "plan_cleanup"}
    return None


def cert_alert_level(days_left: Optional[float]) -> Optional[int]:
    """Let's Encrypt 到期三档：返回触发的提醒档（30/14/7），未到期
    或无法读取 → None（无法读取时由 watchdog 探针另行报 DEGRADED）。"""
    if days_left is None:
        return None
    for tier in sorted(CERT_TIERS):
        if days_left <= tier:
            return tier
    return None


def in_maintenance_window(moment: Optional[datetime] = None, *,
                          start: dtime = DEFAULT_WINDOW_START,
                          end: dtime = DEFAULT_WINDOW_END) -> bool:
    """是否在预批准维护窗口内（默认每天 04:00–04:30）。窗口内自动执行
    仍须留审计记录（由调用方写审计事件，本函数只判时间）。"""
    now = moment or datetime.now(timezone.utc)
    current = now.time().replace(tzinfo=None)
    if start <= end:
        return start <= current < end
    return current >= start or current < end


# -- 备份与恢复演练（复用 security_ops） ----------------------------------------

def backup_policy_summary() -> dict:
    """备份口径摘要：复用 security_ops.BackupPolicy（3-2-1-1-0）与
    BACKUP_RTO_RPO；guardian 不可导入时返回同口径的静态说明，
    并在字段里如实标明来源（不伪装成已接通）。"""
    try:
        from ..guardian.security_ops import BACKUP_RTO_RPO, BackupPolicy
        policy = BackupPolicy()
        return {"source": "guardian.security_ops.BackupPolicy",
                "copies": policy.copies, "media_kinds": policy.media_kinds,
                "offsite_copies": policy.offsite_copies,
                "offline_copies": policy.offline_copies,
                "max_errors": policy.max_errors,
                "rto_rpo": BACKUP_RTO_RPO}
    except Exception:  # noqa: BLE001 - 骨架/单测环境无 guardian 时的诚实降级
        return {"source": "fallback（guardian.security_ops 未导入）",
                "copies": 3, "media_kinds": 2, "offsite_copies": 1,
                "offline_copies": 1, "max_errors": 0,
                "rto_rpo": {},
                "note": "未接通 guardian.security_ops：口径为设计值，"
                        "部署后以 security_ops 为准"}


def record_backup_drill(*, kind: str, target: str, errors: int,
                        detail: str = "") -> dict:
    """记一次恢复演练：复用 security_ops.record_restore_test；
    0 个错误即通过；失败本身由调用方生成 page 级告警（本函数不发告警）。
    guardian 不可导入时返回同口径的诚实降级结果（source 标 fallback），
    不伪装成已接通 security_ops。"""
    if kind not in ("monthly", "quarterly", "yearly"):
        raise ValueError(f"恢复测试类型无效：{kind}")
    try:
        from ..guardian.security_ops import record_restore_test
    except Exception:  # noqa: BLE001 - 骨架/单测环境无 guardian 时的诚实降级
        from datetime import datetime as _dt, timezone as _tz
        return {"kind": kind, "tested_at": _dt.now(_tz.utc).isoformat(),
                "target": target, "errors": errors,
                "passed": errors == 0, "detail": detail,
                "source": "fallback（guardian.security_ops 未导入）"}
    test = record_restore_test(kind=kind, target=target,
                               errors=errors, detail=detail)
    return {"kind": test.kind, "tested_at": test.tested_at,
            "target": test.target, "errors": test.errors,
            "passed": test.passed, "detail": test.detail,
            "source": "guardian.security_ops.RestoreTest"}


# -- 依赖安全公告（只提醒，不自动升级） -----------------------------------------

@dataclass(frozen=True)
class Advisory:
    package: str
    severity: str  # critical / high / medium / low
    summary: str
    fixed_version: str = ""


def check_advisories(advisories: list[Advisory]) -> list[dict]:
    """依赖安全公告：只出提醒清单，按严重度排序；绝不自动升级、
    不改任何依赖版本（升级须 Noah 审批后人工做）。"""
    order = {"critical": 0, "high": 1, "medium": 2, "low": 3}
    reminders = [{
        "package": a.package, "severity": a.severity, "summary": a.summary,
        "fixed_version": a.fixed_version or None,
        "action": "提醒：请人工评估后升级（不自动升级）",
    } for a in advisories]
    reminders.sort(key=lambda r: order.get(r["severity"], 9))
    return reminders


# -- 重启（只出方案，不执行） -----------------------------------------------------

@dataclass(frozen=True)
class RestartPlan:
    unit: str
    command: str  # 描述性命令，供运维/审批方核对，不由本模块执行
    requires_approval: bool = True
    rollback: str = "systemctl status <unit> 确认；失败则按部署六步回滚"


def plan_restart(unit: str, *, approved_by: str = "") -> RestartPlan:
    """重启方案：只产出待审批的方案描述；执行须 Noah 审批后由运维
    或 systemd 兜底完成，本模块不调用 systemctl restart、不给超脑
    sudo 万能钥匙（设计稿 §5.1）。"""
    if approved_by != "noah":
        raise ApprovalRequired("服务重启须 Noah 审批")
    return RestartPlan(unit=unit, command=f"systemctl restart {unit}")
