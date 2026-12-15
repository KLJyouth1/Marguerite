"""超脑控制台能力契约 + 时序数据 + 三张只读聚合快照（本 lane 专属路由）。

只挂本 lane 的路由（自己的 ``APIRouter``，前缀 ``/api/superbrain``）。新增的五个
端点**全部只读**，鉴权一律用 ``alerts_api.owner_or_extension``（owner 会话，或带
``superbrain:act`` 的扩展 token）：

- ``GET /capabilities``：能力契约。客户端据此决定渲染哪些动作卡 / 面板、降级到什么
  程度。响应由本文件里的**单一清单**生成（``ACTION_ROWS`` + ``READ_ENDPOINTS``），
  不手写第二份与实现脱节的副本：每个动作都登记了**真正执行它的端点**，测试据此
  断言「清单里的 type 与实际可执行的动作集合一致」。每个动作另带 ``auth``
  （``owner_or_extension`` = 扩展 token 可直连；``owner`` = 端点只认 owner 会话、
  扩展须经已登录的管理台页面同源代跑），同样与真实路由的鉴权依赖逐条对账。
- ``GET /status/series?hours=24``：大屏画图用的时序数据（探针 / 告警 / 待升级）。
  桶按本地时区整点升序、**连续补零**（没有数据的小时也出 ``up=0,total=0`` /
  ``created=0,acked=0`` / ``count=0``），``probes`` 按 ``name`` 升序。
- ``GET /defense/snapshot``、``GET /evidence/snapshot``、``GET /models/snapshot``：
  三张只读聚合快照。``models_api`` 的读端点只认 ``require_admin``（扩展 token 进不来）；
  ``defense_api`` / ``evidence_api`` 的原路由只认 owner 会话（扩展 token 同样进不来）——
  所以这里给三条 ``owner_or_extension`` 的正规只读通道。

不改任何既有端点的返回形状与鉴权；不新增写入路径（时序数据只读现有探针表、告警库
与待升级判定）。

时序口径（如实说明，不编造）：
- ``probes`` 来自巡检表 ``probes``，在 SQL 里按「探针名 × 小时」聚合，结果集被
  ``168 桶 × 探针数`` 限死，不把整表拉进内存。
- ``alerts.created`` / ``alerts.acked`` 用告警自己的 ``created_at`` / ``acknowledged_at``
  时间戳落桶，是真实历史。
- ``due`` 是「该桶**结束时刻**、且当时已存在的告警，在**当前**确认 / 派发状态下是否
  待升级」——告警库没有历史快照，确认时间与派发状态只能取最新值；只统计
  ``created_at <= 桶结束`` 的告警，绝不把后建的告警算进更早的桶。
"""

from __future__ import annotations

import os
from dataclasses import dataclass
from datetime import datetime, timedelta, timezone
from typing import Optional

from fastapi import APIRouter, Depends, HTTPException, Request

from ..config import ROOT
from ..errors import ApiError
from ..guardian.audit import AuditLog
from . import agent_api, alerts_api, defense_api, models_api
from .alerts import AlertStore, _parse_ts
from .alerts_api import owner_or_extension
from .retention import HOT_RETENTION_DAYS, RetentionPolicy

router = APIRouter(prefix="/api/superbrain", tags=["superbrain-console"])

# -- 契约常量 ---------------------------------------------------------------------

CONTRACT_VERSION = 1
SURFACES = ("sidepanel", "dashboard", "popup", "widget")
TIER_APPROVAL = {
    "read": "none",
    "write": "confirm",
    "write_high": "typed_confirm",
    "browser": "typed_confirm",
}

# 时序查询的有界参数：hours 只取 1..168，桶固定 60 分钟（最多 168 桶 × 探针数）。
SERIES_HOURS_MIN = 1
SERIES_HOURS_MAX = 168
SERIES_HOURS_DEFAULT = 24
BUCKET_MINUTES = 60
# 探针表 ``at`` 是本地时区 ISO 串（``agent_api._now()`` 写入）：前 13 个字符
# （``YYYY-MM-DDTHH``）就是本地小时桶键。
HOUR_KEY_CHARS = 13
SUBSTR_START = 1
PROBE_FIELDS = ("up", "total")
ALERT_FIELDS = ("created", "acked")
DUE_FIELDS = ("count",)
# 证据快照只带最近若干条审计事件（不含 prev_hash / hash）。
EVIDENCE_RECENT_LIMIT = 20

# -- 动作清单（单一真源） ---------------------------------------------------------
#
# 每行：type、tier、evidence（成功路径的外部副作用证据种类）、真正执行它的端点
# （method + 相对 ``/api/superbrain`` 的注册路径）、label、impact。
# label / impact 留空表示「取对话动作登记表」（``agent_api.READ_ACTIONS`` /
# ``agent_api.WRITE_ACTIONS``），不在这里抄第二份副本；登记表里没有的端点型动作
# 才在这里写中文 label 与影响范围（写动作必须写清「会改什么」）。
ACTION_ROWS: tuple[tuple[str, str, str, str, str, str, str], ...] = (
    ("run_probe", "read", "probe_row", "POST", "/agent/actions/read", "", ""),
    ("check_integrity", "read", "none", "POST", "/agent/actions/read", "", ""),
    ("check_maintenance", "read", "none", "POST", "/agent/actions/read", "", ""),
    ("list_roster", "read", "none", "POST", "/agent/actions/read", "", ""),
    ("defense_snapshot", "read", "none", "GET", "/defense/snapshot",
     "看防御快照", "只读：读当前生效封禁 / 锁定、风险榜与封禁阈值，不改任何防御状态"),
    ("evidence_chain", "read", "none", "GET", "/evidence/snapshot",
     "看审计链状态", "只读：校验审计哈希链并读保留期策略，不写任何审计事件"),
    ("models_snapshot", "read", "none", "GET", "/models/snapshot",
     "看模型快照", "只读：读已登记模型的公开配置与生效模型，不含任何密钥值，不改配置"),
    ("ack_alert", "write", "alert_acknowledged", "POST",
     "/alerts/{alert_key:path}/acknowledge", "", ""),
    ("false_positive", "write", "false_positive_logged", "POST",
     "/alerts/{root_cause:path}/false-positive",
     "标记误报",
     "把该根因规则降档一级并写进误报记录：此后新收的同根因告警按降档后的严重度处理，"
     "已发出的历史告警不改"),
    ("escalate_due", "write", "escalation_dispatched", "POST", "/alerts/escalate-due",
     "触发到期升级",
     "扫描当前待升级告警并按即时通道派发：未确认的 ticket 告警会走邮件；"
     "邮件通道未接通时如实返回未发出"),
    ("stop_defense", "write_high", "defense_mode_changed", "POST",
     "/kill-switch/stop-defense", "", ""),
    ("resume_defense", "write_high", "defense_mode_changed", "POST",
     "/kill-switch/resume",
     "恢复自动防御",
     "kill-switch 回到常态：自动防御按审批门继续执行已批准的低风险动作"),
    ("takeover", "write_high", "defense_mode_changed", "POST", "/kill-switch/takeover",
     "人工接管",
     "kill-switch 进入接管态：之后所有动作都要人工点确认，超脑只读、只观察、只起草"),
    ("cleanup", "write_high", "files_deleted", "POST", "/agent/actions/write", "", ""),
    ("revoke_tokens", "write_high", "token_revoked", "POST", "/tokens/revoke-all",
     "吊销扩展 token",
     "吊销扩展 token：被吊销的设备立即失去调用超脑接口的权限，须重新签发"),
    ("unban", "write_high", "ban_removed", "POST", "/defense/unban",
     "解封 IP",
     "提前解除一条生效中的 IP 封禁：该 IP 立即恢复访问；7 天级封禁仍单独记一条审计"),
)

# 动作的执行通道（契约里每个动作的 ``auth`` 字段）：
#   owner_or_extension —— 扩展 token 可直连；
#   owner              —— 端点只认 owner 会话，扩展必须经**已登录的管理台页面**同源代跑
#                         （lib/api.js 的 bridge 回落）；没有管理台标签页时这类动作点不动。
# 单一真源：test_superbrain_capabilities_api.py 会拿它与真实路由的鉴权依赖逐条对账，
# 有人把某个端点从 owner_or_extension 改成 require_roles("owner") 而忘了改这里即判红。
OWNER_ONLY_ACTIONS: frozenset[str] = frozenset({
    "run_probe", "check_integrity", "check_maintenance", "list_roster",
    "escalate_due", "cleanup", "revoke_tokens", "unban",
})

# 扩展会调用的只读端点（相对 ``/api/superbrain``）：含本次新增的五个。
# ``/diagnose`` 是 POST，但只做规则诊断、不调模型也不修东西，按只读登记。
READ_ENDPOINTS: tuple[tuple[str, str], ...] = (
    ("/status", "GET"),
    ("/extension/status", "GET"),
    ("/alerts", "GET"),
    ("/alerts/digest", "GET"),
    ("/agent/state", "GET"),
    ("/maintenance/status", "GET"),
    ("/integrity/status", "GET"),
    ("/agents", "GET"),
    ("/diagnose", "POST"),
    ("/capabilities", "GET"),
    ("/status/series", "GET"),
    ("/defense/snapshot", "GET"),
    ("/evidence/snapshot", "GET"),
    ("/models/snapshot", "GET"),
)


@dataclass(frozen=True)
class ActionSpec:
    """一条动作契约：展示字段 + 真正执行它的端点（供一致性断言使用）。"""

    type: str
    tier: str
    label: str
    impact: str
    evidence: str
    since: int
    method: str
    path: str


def _label_impact(action_type: str, label: str, impact: str) -> tuple[str, str]:
    """label / impact 单一真源：登记表里有就取登记表，否则用清单里写的中文。"""
    meta = agent_api.READ_ACTIONS.get(action_type)
    if meta is not None:
        return str(meta["label"]), str(meta["note"])
    meta = agent_api.WRITE_ACTIONS.get(action_type)
    if meta is not None:
        return str(meta["label"]), str(meta["impact"])
    return label, impact


def action_specs() -> tuple[ActionSpec, ...]:
    """把清单变成动作契约（响应与一致性测试都只认这一份）。"""
    specs = []
    for action_type, tier, evidence, method, path, label, impact in ACTION_ROWS:
        resolved_label, resolved_impact = _label_impact(action_type, label, impact)
        specs.append(ActionSpec(
            type=action_type, tier=tier, label=resolved_label, impact=resolved_impact,
            evidence=evidence, since=CONTRACT_VERSION, method=method, path=path))
    return tuple(specs)


def endpoint_specs() -> tuple[dict, ...]:
    return tuple({"path": path, "method": method, "since": CONTRACT_VERSION}
                 for path, method in READ_ENDPOINTS)


def _now() -> datetime:
    """与既有端点同一口径：UTC 转本机时区（带偏移）。"""
    return datetime.now(timezone.utc).astimezone()


def _iso(moment: datetime) -> str:
    return moment.isoformat(timespec="seconds")


def build_capabilities() -> dict:
    """能力契约响应：全部由清单生成，不含密钥 / 哈希 / 内部路径。"""
    return {
        "contract": CONTRACT_VERSION,
        "server_time": _iso(_now()),
        "surfaces": list(SURFACES),
        "tiers": {tier: {"approval": approval}
                  for tier, approval in TIER_APPROVAL.items()},
        "actions": [
            {"type": spec.type, "tier": spec.tier, "label": spec.label,
             "impact": spec.impact, "evidence": spec.evidence, "since": spec.since,
             # v1 的可选扩展字段：老客户端忽略未知键；新客户端据此决定
             # 「没有管理台标签页时这条动作要不要先禁用并说明原因」。
             "auth": "owner" if spec.type in OWNER_ONLY_ACTIONS else "owner_or_extension"}
            for spec in action_specs()
        ],
        "endpoints": list(endpoint_specs()),
    }


# -- 时序 ------------------------------------------------------------------------

def _hour_key(moment: datetime) -> str:
    return moment.strftime("%Y-%m-%dT%H")


def _bucket_starts(now: datetime, hours: int) -> list[datetime]:
    """桶起点（本地整点、升序）：最后一桶是**上一个完整小时**，不含未来。"""
    end = now.replace(minute=0, second=0, microsecond=0)
    return [end - timedelta(hours=hours - index) for index in range(hours)]


def _continuous_series(starts: list[datetime], counts: dict, fields: tuple[str, ...]) -> list[dict]:
    """按桶升序连续输出：``counts`` 里没有的桶补零（客户端据此画连续图）。"""
    rows = []
    for start in starts:
        bucket = counts.get(_hour_key(start)) or {}
        row = {"t": _iso(start)}
        for field in fields:
            row[field] = int(bucket.get(field, 0))
        rows.append(row)
    return rows


def _probe_counts(starts: list[datetime]) -> dict[str, dict[str, dict[str, int]]]:
    """探针表按「探针名 × 小时桶」聚合：up=成功数、total=行数。

    聚合在 SQL 里完成，返回行数被「探针数 × 桶数 × 2」限死；时间窗用 ``at`` 的
    字符串范围裁剪（``at`` 由 ``agent_api._now()`` 写入，同一进程同一偏移）。
    """
    if not starts:
        return {}
    lower = _iso(starts[0])
    upper = _iso(starts[-1] + timedelta(minutes=BUCKET_MINUTES))
    with agent_api._conn() as connection:
        rows = connection.execute(
            "SELECT name, ok, substr(at, ?, ?) AS bucket, COUNT(*) AS n "
            "FROM probes WHERE at >= ? AND at < ? GROUP BY name, ok, bucket",
            (SUBSTR_START, HOUR_KEY_CHARS, lower, upper)).fetchall()
    counts: dict[str, dict[str, dict[str, int]]] = {}
    for name, ok, bucket, n in rows:
        entry = counts.setdefault(name, {}).setdefault(bucket, {"up": 0, "total": 0})
        entry["total"] += int(n)
        if ok:
            entry["up"] += int(n)
    return counts


def _probe_series(starts: list[datetime]) -> list[dict]:
    counts = _probe_counts(starts)
    names = sorted({name for name, _host, _port in agent_api.PROBES} | set(counts))
    return [{"name": name,
             "buckets": _continuous_series(starts, counts.get(name, {}), PROBE_FIELDS)}
            for name in names]


def _bucket_key_of(value: object) -> Optional[str]:
    """告警时间戳 → 本地小时桶键；读不到 / 解析不了就返回 None（不猜）。"""
    if not value:
        return None
    try:
        moment = _parse_ts(str(value)).astimezone()
    except (TypeError, ValueError):
        return None
    return _hour_key(moment)


def _created_moment(alert: object) -> Optional[datetime]:
    try:
        return _parse_ts(str(getattr(alert, "created_at", "")))
    except (TypeError, ValueError):
        return None


def _alert_counts() -> dict[str, dict[str, int]]:
    """告警落桶：created 用 created_at、acked 用 acknowledged_at（真实时间戳）。"""
    counts: dict[str, dict[str, int]] = {}
    for alert in alerts_api.alert_store.alerts:
        created = _bucket_key_of(getattr(alert, "created_at", ""))
        if created is not None:
            counts.setdefault(created, {"created": 0, "acked": 0})["created"] += 1
        acked = _bucket_key_of(getattr(alert, "acknowledged_at", ""))
        if acked is not None:
            counts.setdefault(acked, {"created": 0, "acked": 0})["acked"] += 1
    return counts


def _due_counts(starts: list[datetime]) -> dict[str, dict[str, int]]:
    """每个桶结束时刻的待升级条数。

    判定口径直接借用告警库自己的 ``due_escalations`` / ``escalation_channel``
    （只把告警集合收窄到「该时刻已存在」的那部分），不另写一套升级规则；
    确认与派发状态没有历史快照，只能取当前值。
    """
    pairs = []
    for alert in alerts_api.alert_store.alerts:
        moment = _created_moment(alert)
        if moment is not None:
            pairs.append((moment, alert))
    pairs.sort(key=lambda item: item[0])
    view = AlertStore()  # 只借升级判定口径，不带任何历史状态
    existing: list = []
    cursor = 0
    counts: dict[str, dict[str, int]] = {}
    for start in starts:
        end = start + timedelta(minutes=BUCKET_MINUTES)
        while cursor < len(pairs) and pairs[cursor][0] <= end:
            existing.append(pairs[cursor][1])
            cursor += 1
        view.alerts = existing
        counts[_hour_key(start)] = {"count": len(view.due_escalations(now=end))}
    return counts


def build_series(hours: int, *, now: Optional[datetime] = None) -> dict:
    """时序响应：桶连续补零、顺序稳定；hours 越界抛 400。"""
    if hours < SERIES_HOURS_MIN or hours > SERIES_HOURS_MAX:
        raise ApiError(400, "SERIES_HOURS_OUT_OF_RANGE",
                       f"hours 只能取 {SERIES_HOURS_MIN}..{SERIES_HOURS_MAX}")
    moment = now or _now()
    starts = _bucket_starts(moment, hours)
    return {
        "hours": hours,
        "bucket_minutes": BUCKET_MINUTES,
        "generated_at": _iso(moment),
        "probes": _probe_series(starts),
        "alerts": _continuous_series(starts, _alert_counts(), ALERT_FIELDS),
        "due": _continuous_series(starts, _due_counts(starts), DUE_FIELDS),
    }


# -- 端点 ------------------------------------------------------------------------

@router.get("/capabilities")
def superbrain_capabilities(request: Request, _: dict = Depends(owner_or_extension)):
    """能力契约：客户端据此决定渲染哪些动作卡 / 面板与降级程度。"""
    return build_capabilities()


@router.get("/status/series")
def superbrain_status_series(request: Request, hours: int = SERIES_HOURS_DEFAULT,
                             _: dict = Depends(owner_or_extension)):
    """大屏时序：探针可用率、告警产生 / 确认数、待升级条数（桶连续补零）。"""
    return build_series(hours)


@router.get("/defense/snapshot")
def defense_snapshot(request: Request, _: dict = Depends(owner_or_extension)):
    """防御器只读聚合快照（扩展 token 的正规只读通道；不含密钥）。"""
    try:
        defense_api.get_engine()
    except HTTPException:
        return {"connected": False, "note": "防御引擎未注入：未接通",
                "status": None, "bans": None, "locks": None, "config": None}
    return {
        "connected": True,
        "status": defense_api.defense_status(),
        "bans": defense_api.list_bans()["bans"],
        "locks": defense_api.list_locks()["locks"],
        "config": defense_api.defense_config(),
    }


def _audit_log(request: Request) -> AuditLog:
    """与证据路由同一个审计库：优先用挂载方注入的工厂，否则按同一环境变量自建。"""
    factory = getattr(request.app.state, "superbrain_audit_log_factory", None)
    if callable(factory):
        return factory()
    return AuditLog(os.environ.get("SUPERBRAIN_AUDIT_DB", str(ROOT / "audit.db")))


@router.get("/evidence/snapshot")
def evidence_snapshot(request: Request, _: dict = Depends(owner_or_extension)):
    """审计链只读聚合快照：链校验结果 + 保留期策略 + 最近事件（不含哈希）。"""
    log = _audit_log(request)
    try:
        chain_ok, broken_at = log.verify()
        recent = log.list(limit=EVIDENCE_RECENT_LIMIT)
    finally:
        log.close()
    policy = RetentionPolicy()
    return {
        "connected": True,
        "chain": {"ok": chain_ok, "broken_at": broken_at},
        "retention": {"hot_days": policy.hot_days,
                      "hot_days_default": HOT_RETENTION_DAYS,
                      "cold_archive_prefix": policy.cold_archive_prefix},
        "recent_events": [
            {"id": event.id, "created_at": event.created_at, "run_id": event.run_id,
             "actor": event.actor, "action": event.action, "target": event.target,
             "result": event.result}
            for event in recent
        ],
    }


@router.get("/models/snapshot")
def models_snapshot(request: Request, _: dict = Depends(owner_or_extension)):
    """模型只读聚合快照：公开配置 + 生效模型 + 顾问配置（``public_dict`` 不含密钥）。"""
    store = models_api._store(request)
    models = [config.public_dict() for config in store.list_models()]
    active = store.get_active()
    flow = models_api._flow(request, store)
    return {
        "connected": True,
        "models": models,
        "active_model_id": active.id if active is not None else None,
        "advisor": flow.config.to_dict() if flow is not None else None,
    }
