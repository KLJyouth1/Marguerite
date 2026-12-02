"""大管家指挥台只读状态端点（闭环审计 D-01，2026-11-30）。

只暴露本地已有真实状态，绝不编造数据、绝不伪造晨报内容、绝不伪造审批项。
全部 9 个端点只读（GET），不接受任何执行类请求；真正能指挥执行仍须
Noah 配模型凭证与服务器部署（见 guardian.html“叫停与接管”）。

落点与数据来源：
- ``/agents`` —— 名册定义来自 ``agents.roster_summary()``（真实静态定义）
  与 ``subagents.BATCHES`` / ``batch_of()``（分批上线编排）；状态、成本、
  失败日志等动态字段在 ``roster_summary()`` 里本身就是“未接通”，不在此伪造。
- ``/model-config`` —— 注册表快照来自 ``registry.ModelRegistry`` +
  ``register_fara_7b_local()``（真实本地定义：provider ``local-fara`` /
  model ``fara-7b``）；但注册表是内存态、未持久化，且未接入任何在线模型、
  未探测，所以本端点状态仍是“未接通”，快照只说明“注册表里现在有什么”。
- ``/audit`` —— 审计日志尾部。``audit.AuditLog`` 是文件型 SQLite 库，但包内
  没有任何地方配置过它的文件路径、没有任何实例在写日志，所以默认返回
  “未接通”。部署方显式设置环境变量 ``GUARDIAN_AUDIT_DB`` 指向已存在的
  审计库文件后，本端点才读尾部；读取时把库文件拷到临时目录再打开，
  GET 对原路径零写入（WAL 库直接只读打开仍会新建 -wal/-shm 边车文件），
  绝不在 GET 里建库、建表或写盘；哈希链按 ``audit._entry_hash`` 同款算法重算校验。
- ``/morning-brief``、``/approvals``、``/opinion``、``/douyin/queue``、
  ``/douyin/analytics``、``/pending`` —— 无数据源，返回诚实“未接通”+ 原因，
  数量字段用 ``null``（未知），不用 ``0`` 冒充“已核实为零”。

鉴权：与其它后台路由同款，``require_roles("owner")``（指挥台仅所有者
Noah 可见，见 website/admin/guardian.html“可见角色”）；未登录返回 401，
非所有者返回 403，不返回空列表冒充“暂无数据”。

计费口径只引用、不改动：1 积分 = 0.0024 美元上游成本（计费模型，提交
1498d4a）。本模块不碰任何计费数字。
"""

from __future__ import annotations

import hashlib
import json
import os
import shutil
import sqlite3
import tempfile
from dataclasses import asdict
from datetime import datetime, timezone
from typing import Any

from fastapi import APIRouter, Depends, Query

from ..auth import require_roles
from .agents import roster_summary
from .audit import _entry_hash
from .registry import ModelRegistry, mask_credential_ref, register_fara_7b_local
from .subagents import BATCHES, batch_of

router = APIRouter(prefix="/api/v1/admin/guardian", tags=["guardian-admin"])

OWNER = Depends(require_roles("owner"))

NOT_CONNECTED = "未接通"

# 审计日志视图的分页默认值与上限（硬编码门禁：具名常量而非魔法数）。
AUDIT_LIMIT_DEFAULT = 50
AUDIT_LIMIT_MAX = 200


def _now_iso() -> str:
    return datetime.now(timezone.utc).isoformat()


def _not_connected(reason: str, **extra: Any) -> dict[str, Any]:
    body: dict[str, Any] = {
        "status": NOT_CONNECTED,
        "reason": reason,
        "generated_at": _now_iso(),
    }
    body.update(extra)
    return body


# ---------------------------------------------------------------------------
# 晨报 / 审批队列 / 待决汇总：无数据源，诚实“未接通”
# ---------------------------------------------------------------------------

@router.get("/morning-brief")
def morning_brief(_: dict = OWNER) -> dict[str, Any]:
    """晨报（昨夜做了什么、待决什么、可忽略什么）。

    晨报由大管家运行链夜间运行后产出；运行链未部署、无运行记录，无法生成。
    绝不编造晨报内容。
    """
    return _not_connected(
        "晨报未接通：大管家运行链未部署，夜间无人运行、无运行记录，"
        "无法生成晨报；绝不编造“昨夜做了什么”。"
        "接通条件：Noah 配好模型凭证、服务器部署运行链并跑过一夜。",
        brief=None,
        generated_at=None,
        source="server/app/guardian/orchestrator.py（晨报生成未接入运行链）",
    )


@router.get("/approvals")
def approvals(_: dict = OWNER) -> dict[str, Any]:
    """审批队列：批准 / 拒绝 / 修改后批准 / 升级（四态）。

    队列需 review 模块与运行链写入待决事项；当前无待决事项存储，队列未部署。
    队列为空时不显示示例卡片、不编造待决事项；空列表不代表“已核实无待决事项”。
    """
    return _not_connected(
        "审批队列未接通：无待决事项存储，队列未部署；"
        "审批卡片需运行链写入（做什么、为什么、怎么回滚、证据 diff），"
        "当前没有任何真实待决事项。",
        items=[],
        total=None,
        source="server/app/guardian/review.py（审批写入未接入运行链）",
    )


@router.get("/pending")
def pending(_: dict = OWNER) -> dict[str, Any]:
    """总览“大管家待决”：审批队列数、未完成领域数、告警数。

    待决汇总需审批队列、子智能体上线进度与告警三处真实数据源；三处均未接通，
    无法汇总，数量字段用 null（未知），不用 0 冒充“已核实为零”。
    """
    return _not_connected(
        "待决汇总未接通：审批队列、子智能体上线进度、告警三处数据源均未接通，"
        "无法汇总待决数。",
        pending_approvals=None,
        unfinished_domains=None,
        alerts=None,
        items=[],
        source="server/app/guardian/review.py、subagents.py（均未接入运行链）",
    )


# ---------------------------------------------------------------------------
# 九子智能体名册：真实静态定义 + 动态字段诚实“未接通”
# ---------------------------------------------------------------------------

@router.get("/agents")
def agents(_: dict = OWNER) -> dict[str, Any]:
    """九个子智能体名册。

    名册定义（职责、管控线、最高风险动作、工具 allow-list、明确没有的工具）
    来自服务端 ``agents.py``，分批上线编排来自 ``subagents.py``，是真实数据。
    状态、成本、失败日志、提示词 / 规则版本等动态字段未接通，
    ``roster_summary()`` 本身即返回“未接通”，不在此伪造。
    """
    entries = roster_summary()
    for entry in entries:
        batch_no = batch_of(entry["id"])
        entry["batch"] = batch_no
        entry["batch_reason"] = BATCHES[batch_no]["reason"] if batch_no else None
    return {
        "status": "部分接通",
        "reason": "名册定义来自服务端 agents.py / subagents.py（真实）；"
                  "状态、成本、失败日志等动态字段未接通，大管家运行链未部署。",
        "generated_at": _now_iso(),
        "total": len(entries),
        "agents": entries,
        "batches": {
            str(number): {
                "agents": list(batch["agents"]),
                "reason": batch["reason"],
            }
            for number, batch in sorted(BATCHES.items())
        },
        "source": "server/app/guardian/agents.py:roster_summary、"
                  "server/app/guardian/subagents.py:BATCHES",
    }


# ---------------------------------------------------------------------------
# 审计日志尾部：默认未接通；显式配置后只读读尾部
# ---------------------------------------------------------------------------

def _read_audit_tail(path: str, limit: int) -> dict[str, Any]:
    """只读读审计库尾部。

    审计库是 WAL 模式（``audit.py`` 的 schema 设了 ``journal_mode=WAL``），
    直接 ``mode=ro`` 打开仍会在原目录新建 ``-wal`` / ``-shm`` 边车文件，
    所以“只读”不能靠打开方式保证：本函数把库文件（连同 ``-wal``，如有）
    拷到临时目录再打开读，GET 对原路径零写入、零新建文件；临时目录随即删除。
    哈希链按 ``audit._entry_hash`` 同款算法重算；条目超过 5000 条时不全量
    校验，``chain_ok`` 置 null 并在 reason 里说明。
    """
    if not os.path.exists(path):
        return _not_connected(
            f"审计日志未接通：GUARDIAN_AUDIT_DB 指向的文件不存在（{path}），"
            "大管家运行链未写入任何审计事件。",
            entries=[], total=None, chain_ok=None,
            source="server/app/guardian/audit.py（AuditLog 未配置路径、无实例在写日志）",
        )
    try:
        with tempfile.TemporaryDirectory(prefix="guardian-audit-read-") as tmp:
            copy_path = os.path.join(tmp, "audit.db")
            shutil.copy2(path, copy_path)
            wal_path = path + "-wal"
            if os.path.exists(wal_path):
                shutil.copy2(wal_path, copy_path + "-wal")
            conn = sqlite3.connect(copy_path)
            conn.row_factory = sqlite3.Row
            try:
                total = conn.execute("SELECT COUNT(*) FROM audit_log").fetchone()[0]
                rows = conn.execute(
                    "SELECT id, created_at, run_id, actor, action, target, result,"
                    " reason_code, approver, task_id, prev_hash, hash"
                    " FROM audit_log ORDER BY id DESC LIMIT ?",
                    (limit,),
                ).fetchall()
                entries = [dict(r) for r in rows]
                chain_ok: bool | None = None
                if total <= 5000:
                    all_rows = conn.execute(
                        "SELECT created_at, run_id, actor, action, target, result,"
                        " reason_code, approver, task_id, prev_hash, hash"
                        " FROM audit_log ORDER BY id ASC"
                    ).fetchall()
                    prev = "GENESIS"
                    chain_ok = True
                    for row in all_rows:
                        payload = json.dumps({
                            "created_at": row["created_at"], "run_id": row["run_id"],
                            "actor": row["actor"], "action": row["action"],
                            "target": row["target"], "result": row["result"],
                            "reason_code": row["reason_code"],
                            "approver": row["approver"], "task_id": row["task_id"],
                        }, ensure_ascii=False, sort_keys=True)
                        if row["prev_hash"] != prev or row["hash"] != _entry_hash(prev, payload):
                            chain_ok = False
                            break
                        prev = row["hash"]
            finally:
                conn.close()
    except sqlite3.OperationalError as exc:
        return _not_connected(
            f"审计日志未接通：审计库文件存在但无法读取（{exc}）；"
            "可能不是大管家审计库（缺少 audit_log 表）或文件损坏。",
            entries=[], total=None, chain_ok=None,
            source="server/app/guardian/audit.py",
        )
    return {
        "status": "已接通",
        "reason": "审计日志尾部来自服务端配置的审计库文件（只追加 + 哈希链）；"
                  "日志只记事实、不记评价，密钥与完整个人数据已在写入时脱敏。",
        "generated_at": _now_iso(),
        "entries": entries,
        "total": total,
        "chain_ok": chain_ok,
        "chain_note": None if chain_ok is not None else "条目超过 5000 条，未全量校验哈希链。",
        "source": "server/app/guardian/audit.py（AuditLog.list 同款字段，拷临时副本读）",
    }


@router.get("/audit")
def audit(
    limit: int = Query(default=AUDIT_LIMIT_DEFAULT, ge=1, le=AUDIT_LIMIT_MAX),
    _: dict = OWNER,
) -> dict[str, Any]:
    """审计日志视图：尾部 + 哈希链校验结果。

    默认未接通：包内没有任何地方配置过审计库文件路径、没有任何实例在写日志。
    部署方显式设置环境变量 ``GUARDIAN_AUDIT_DB`` 指向已存在的审计库文件后，
    本端点才读尾部；读取时拷临时副本，GET 对原路径零写入。
    """
    path = os.environ.get("GUARDIAN_AUDIT_DB", "").strip()
    if not path:
        return _not_connected(
            "审计日志未接通：服务端未配置审计库文件路径（环境变量 "
            "GUARDIAN_AUDIT_DB 未设置），大管家运行链未部署、没有任何实例"
            "在写审计日志；AuditLog 类存在但无实例在用。",
            entries=[], total=None, chain_ok=None,
            source="server/app/guardian/audit.py（AuditLog 未配置路径、无实例在写日志）",
        )
    return _read_audit_tail(path, limit)


# ---------------------------------------------------------------------------
# 模型配置：注册表快照是真实本地定义，但无可用模型，状态仍是“未接通”
# ---------------------------------------------------------------------------

def _registry_snapshot() -> dict[str, Any]:
    """注册表快照：内存态注册表 + 本地 Fara-7B 定义。

    注册表不做持久化、不发网络请求；快照只说明“注册表里现在有什么”，
    不是“已配置可用模型”。凭证只显示掩码（``mask_credential_ref``），
    绝不回显密钥明文；本地 vLLM 的 ``credential_ref`` 留空是正常状态。
    """
    registry = ModelRegistry()
    register_fara_7b_local(registry)
    providers = [{
        "id": p.id,
        "display_name": p.display_name,
        "protocol": p.protocol.value,
        "base_url": p.base_url,
        "credential_masked": mask_credential_ref(p.credential_ref),
        "last_verified_at": p.last_verified_at,
    } for p in registry.providers.values()]
    models = [{
        "id": m.id,
        "provider_id": m.provider_id,
        "model_name": m.model_name,
        "display_name": m.display_name,
        "capabilities": {
            "flags": asdict(m.capabilities.flags),
            "snapshot_at": m.capabilities.snapshot_at,
            "source": m.capabilities.source,
            "stale": m.capabilities.is_stale(),
        },
        "price_snapshot": dict(m.price_snapshot),
        "price_snapshot_at": m.price_snapshot_at,
    } for m in registry.models.values()]
    return {
        "providers": providers,
        "models": models,
        "groups": [
            {"role": g.role, "model_id": g.model_id}
            for g in registry.groups.values()
        ],
        "version": registry.version,
        "changes": [],
        "stale_models": registry.stale_models(),
    }


@router.get("/model-config")
def model_config(_: dict = OWNER) -> dict[str, Any]:
    """模型配置区：Noah 只填四项（凭证引用、接入地址、协议、模型名）。

    注册表快照是真实本地定义（本地 Fara-7B：实验性、未部署 vLLM 端点、
    未探测），但大管家运行链未部署、未接入任何在线模型、没有任何模型
    通过探测，所以本端点状态仍是“未接通”。换模型只改配置，不改业务代码；
    凭证只存引用，后台只显示掩码。
    """
    return _not_connected(
        "模型未配置：大管家运行链未部署，未接入任何在线模型；注册表内仅有"
        "本地 Fara-7B 定义（实验性、未部署 vLLM 端点、未探测），不是可用模型配置。"
        "接通条件：Noah 在后台填四项并通过一键探测。",
        configured=False,
        registry=_registry_snapshot(),
        source="server/app/guardian/registry.py（ModelRegistry + register_fara_7b_local）",
    )


# ---------------------------------------------------------------------------
# 抖音分区：OAuth 未授权、官方接口未接通，诚实“未接通”
# ---------------------------------------------------------------------------

@router.get("/douyin/queue")
def douyin_queue(_: dict = OWNER) -> dict[str, Any]:
    """抖音发布队列：草稿 → 待审核 → 已批准 → 已递交抖音 → 待人在抖音内确认
    → 已发布 / 审核中 → 已回收数据 → 已复盘。

    发布状态机仅为本地定义（``douyin.py``），无队列存储、无 OAuth 授权，
    无已批准的发布准备包。“已递交”与“已发布”是两个状态；video.create
    不在任何阶段的范围内；“24 小时自动发布”不在任何阶段的范围内。
    """
    return _not_connected(
        "抖音发布队列未接通：OAuth 未授权（access_token 15 天、refresh_token "
        "30 天，需 Noah 在抖音侧同意授权并通过开放平台应用审核），"
        "无已批准的发布准备包，队列无数据。",
        oauth="未授权",
        items=[],
        total=None,
        source="server/app/guardian/douyin.py（发布状态机仅为本地定义）",
    )


@router.get("/douyin/analytics")
def douyin_analytics(_: dict = OWNER) -> dict[str, Any]:
    """抖音数据回收：官方视频数据接口，只读自家账号。

    官方视频数据接口待授权后接；每条记两个时间点（发布后 20–30 小时、
    第 7 天）；与账号自身中位数比，不跨账号比；离线数据 30 天窗口。
    """
    return _not_connected(
        "抖音数据回收未接通：官方视频数据接口待 OAuth 授权后接，"
        "无回收数据；只读自家账号，不碰他人账号数据。",
        items=[],
        window_days=30,
        source="server/app/guardian/douyin.py（回收两时间点仅为本地定义）",
    )


# ---------------------------------------------------------------------------
# 舆情：无数据源，诚实“未接通”
# ---------------------------------------------------------------------------

@router.get("/opinion")
def opinion(_: dict = OWNER) -> dict[str, Any]:
    """舆情监督：全网提及监测、分级、溯源、复核触发；只监测、不定性、不回应。

    七个监测渠道（M-1–M-7）与 Google Alerts 均未接入，固定人工扫读未开始，
    无提及数据。舆情分级 N1/N2/N3 按管控稿 §7；舆情本身不是证据，
    舆情触发的是“复核”，不是“处置”。
    """
    return _not_connected(
        "舆情未接通：七个监测渠道（M-1–M-7）与 Google Alerts 均未接入，"
        "固定人工扫读未开始，无提及数据。",
        mentions=[],
        levels={"N1": None, "N2": None, "N3": None},
        source="server/app/guardian/agents.py（agent-opinion 定义，未接入监测渠道）",
    )
