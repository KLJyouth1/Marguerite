"""管控闭环规则引擎 —— FastAPI 路由。

后台端（``/api/v1/admin/*``）：路径与已上桥后台页面引用的接口名
逐字一致（review-skills.html / review-demos.html / audit.html /
users.html / user-detail.html 里写的 ``/api/v1/admin/...``），页面
不再调不存在的接口。
个人中心端（``/api/v1/account/governance/*``）：只返回本人数据，
不接受任何「查谁」的参数（与 ``account_api.py`` 同一约定）。

权限：后台写操作一律 ``require_roles``（服务端已实现的角色只有
owner / operator / reviewer；设计稿四层里的“财务 / 只读”角色在
服务端代码里尚不存在，本路由不发明角色名——见 implementation 文档）。
读操作同理；导出 CSV 需要 owner / operator（只读角色可查、不可导出，
设计稿 §9 audit 页口径——只读角色既不存在，导出先只放 owner /
operator，角色扩展时再放开）。

本文件只做“HTTP 形状 → 引擎调用 → HTTP 形状”的翻译，不写规则：
规则在 ``rules.py``，执行在 ``engine.py``。
"""

from __future__ import annotations

import csv
import io
import sqlite3
from typing import Literal

from fastapi import APIRouter, Depends, Query, Request
from fastapi.responses import PlainTextResponse
from pydantic import BaseModel, ConfigDict, Field

from ..auth import require_admin, require_roles
from ..db import connect
from ..errors import ApiError
from ..multitenant.api import current_identity
from . import engine as engine_mod
from . import rules, store
from .engine import GovernanceEngine, GovernanceError

router = APIRouter(prefix="/api/v1/admin", tags=["governance-admin"])
user_router = APIRouter(prefix="/api/v1/account/governance",
                        tags=["governance-account"])

REVIEW_ROLES = rules.GOVERNANCE_REVIEW_ROLES
USER_ACTION_ROLES = rules.GOVERNANCE_USER_ACTION_ROLES
AUDIT_READ_ROLES = rules.GOVERNANCE_AUDIT_READ_ROLES

# GovernanceError.code → HTTP 状态（main.py 的 ApiError 处理器会按
# {"ok": False, "code", "error"} 返回，与全站一致）。
_ERROR_STATUS = {
    "ITEM_NOT_FOUND": 404,
    "REPORT_NOT_FOUND": 404,
    "APPEAL_NOT_FOUND": 404,
    "TARGET_NOT_FOUND": 404,
    "HUMAN_REQUIRED": 403,
    "AUTO_FORBIDDEN": 403,
    "RBAC_FORBIDDEN": 403,
    "APPEAL_SAME_REVIEWER": 403,
    "NOT_AUTHOR": 403,
    "INVALID_TRANSITION": 409,
    "INVALID_STATE": 409,
    "REPORT_CLOSED": 409,
    "APPEAL_CLOSED": 409,
}


def _raise(exc: GovernanceError) -> None:
    raise ApiError(_ERROR_STATUS.get(exc.code, 400), exc.code, exc.message)


def _engine_dep(request: Request):
    """每请求一个引擎实例（同一 SQLite 连接上建表幂等）。

    管控表当前只接 SQLite 路径：财务账本一阶段的 MySQL 迁移轨道
    未落地前，MySQL 方言下建表语句未经翻译层验证——不静默降级，
    直接报 501（诚实口径）。
    """
    settings = request.app.state.settings
    connection = connect(settings.database_url)
    if not isinstance(connection, sqlite3.Connection):
        try:
            connection.close()
        except Exception:
            pass
        raise ApiError(
            501, "GOVERNANCE_MYSQL_PENDING",
            "管控规则引擎当前只接 SQLite 路径；MySQL 迁移待财务账本一阶段的迁移轨道")
    try:
        yield GovernanceEngine(connection)
    finally:
        connection.close()


class ReasonInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    reason: str = Field(min_length=1, max_length=500)
    rule_id: str | None = Field(default=None, max_length=120)


class L1Input(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    checks: dict[str, bool] = Field(default_factory=dict)
    evidence: str = Field(min_length=1, max_length=2000)


class SubmitItemInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    title: str = Field(min_length=1, max_length=200)
    kind: Literal["skill", "demo"]


class ReportInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    category: str = Field(min_length=1, max_length=40)
    detail: str = Field(default="", max_length=2000)


class AppealInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    reason: str = Field(min_length=1, max_length=500)


class AppealDecideInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    uphold: bool
    note: str = Field(min_length=1, max_length=500)


def _actor(identity: dict) -> tuple[str, str | None]:
    return (identity.get("username") or identity.get("admin_user_id") or "?",
            identity.get("admin_role"))


# ---------------------------------------------------------------- 后台：审核队列
@router.get("/review/skills")
def list_skill_queue(state: str | None = Query(default=None),
                     limit: int = Query(default=100, ge=1, le=200),
                     engine: GovernanceEngine = Depends(_engine_dep),
                     _: dict = Depends(require_roles(*REVIEW_ROLES))):
    try:
        items = engine.list_queue("skill", state=state, limit=limit)
    except GovernanceError as exc:
        _raise(exc)
    return {"items": items}


@router.get("/review/demos")
def list_demo_queue(state: str | None = Query(default=None),
                    limit: int = Query(default=100, ge=1, le=200),
                    engine: GovernanceEngine = Depends(_engine_dep),
                    _: dict = Depends(require_roles(*REVIEW_ROLES))):
    try:
        items = engine.list_queue("demo", state=state, limit=limit)
    except GovernanceError as exc:
        _raise(exc)
    return {"items": items}


# ---------------------------------------------------------------- 后台：举报队列
@router.get("/review/reports")
def list_reports(status: str | None = Query(default=None),
                 limit: int = Query(default=100, ge=1, le=200),
                 engine: GovernanceEngine = Depends(_engine_dep),
                 _: dict = Depends(require_roles(*REVIEW_ROLES))):
    """举报队列（只读）：指挥台“待处理举报数”卡片的数据来源
    （2026-11-30 闭环审计 D-05：此前卡片误指 Skill 队列接口）。
    本路由写在 /review/{kind}/{item_id} 之前是防御性顺序：详情路由
    的 kind 是 Literal["skill", "demo"]，"reports" 本就会被 422 拒绝，
    不会误匹配；但显式路由先注册仍是更稳妥的写法。"""
    try:
        items = engine.list_reports(status=status, limit=limit)
    except GovernanceError as exc:
        _raise(exc)
    return {"items": items}


@router.get("/review/{kind}/{item_id}")
def review_detail(kind: Literal["skill", "demo"], item_id: str,
                  engine: GovernanceEngine = Depends(_engine_dep),
                  _: dict = Depends(require_roles(*REVIEW_ROLES))):
    try:
        item = engine._get_item(item_id)
        if item["kind"] != kind:
            raise GovernanceError("KIND_MISMATCH", "审核对象类型与记录不符")
        events = engine.get_item_events(item_id)
    except GovernanceError as exc:
        _raise(exc)
    return {"item": item, "events": events}


@router.post("/review/{kind}/{item_id}/l1")
def review_l1(kind: Literal["skill", "demo"], item_id: str, payload: L1Input,
              engine: GovernanceEngine = Depends(_engine_dep),
              identity: dict = Depends(require_roles(*REVIEW_ROLES))):
    """记录一次 L1 四项核对（人工或外部脚本跑出的真实结果 + 证据）。

    L1 自动扫描代码尚未实现（设计稿 §10 H03）：本接口不伪造扫描，
    只记录附证据的核对结果；无证据（evidence 为空）拒绝记录。
    """
    try:
        item = engine._get_item(item_id)
        if item["kind"] != kind:
            raise GovernanceError("KIND_MISMATCH", "审核对象类型与记录不符")
        out = engine.l1_screen(item_id, payload.checks,
                               evidence=payload.evidence)
    except GovernanceError as exc:
        _raise(exc)
    return {"item": out}


@router.post("/review/{kind}/{item_id}/{action}")
def review_decide(kind: Literal["skill", "demo"], item_id: str,
                  action: Literal["approve", "reject", "freeze", "restore",
                                  "remove"],
                  payload: ReasonInput,
                  engine: GovernanceEngine = Depends(_engine_dep),
                  identity: dict = Depends(require_roles(*REVIEW_ROLES))):
    actor, role = _actor(identity)
    try:
        item = engine._get_item(item_id)
        if item["kind"] != kind:
            raise GovernanceError("KIND_MISMATCH", "审核对象类型与记录不符")
        out = engine.decide(item_id, action, actor, role,
                            reason=payload.reason, rule_id=payload.rule_id)
    except GovernanceError as exc:
        _raise(exc)
    return {"item": out}


# ---------------------------------------------------------------- 后台：申诉复核
@router.post("/review/appeals/{appeal_id}/decide")
def appeal_decide(appeal_id: str, payload: AppealDecideInput,
                  engine: GovernanceEngine = Depends(_engine_dep),
                  identity: dict = Depends(require_roles(*REVIEW_ROLES))):
    actor, role = _actor(identity)
    try:
        out = engine.decide_appeal(appeal_id, actor, role,
                                   uphold=payload.uphold, note=payload.note)
    except GovernanceError as exc:
        _raise(exc)
    return {"appeal": out}


# ---------------------------------------------------------------- 后台：用户梯度处置
_USER_ACTIONS = {"warn": "G1", "mute": "G2", "suspend": "G3"}


@router.post("/users/{user_id}/{action}")
def user_gradient(user_id: str, action: Literal["warn", "mute", "suspend"],
                  payload: ReasonInput,
                  engine: GovernanceEngine = Depends(_engine_dep),
                  identity: dict = Depends(require_roles(*USER_ACTION_ROLES))):
    """警告（G1）/ 禁言（G2）/ 停用（G3）。G3 必须人工复核（本接口本身
    就是人工调用）；只动分发，不动用户本地已安装的东西。删除用户
    （DELETE）不在本引擎里：删号是不可逆操作，需 Noah 单独确认，见
    implementation 文档。"""
    actor, role = _actor(identity)
    try:
        out = engine.apply_gradient(
            user_id, _USER_ACTIONS[action], payload.rule_id,
            reason=payload.reason, actor=actor, actor_role=role,
            source_type="admin", source_id=f"admin:{actor}")
    except GovernanceError as exc:
        _raise(exc)
    return out


@router.get("/users/{user_id}/governance")
def user_governance(user_id: str,
                    engine: GovernanceEngine = Depends(_engine_dep),
                    _: dict = Depends(require_roles(*AUDIT_READ_ROLES))):
    return {
        "user_id": user_id,
        "trust_score": engine.trust_score(user_id),
        "active_strikes": engine.active_strikes(user_id),
        "penalty_records": engine.penalty_records(user_id),
        "reporter_accuracy": engine.reporter_accuracy(user_id),
    }


# ---------------------------------------------------------------- 后台：审计日志
@router.get("/audit")
def audit_list(action: str | None = Query(default=None),
               actor: str | None = Query(default=None),
               object_type: str | None = Query(default=None),
               object_id: str | None = Query(default=None),
               since_ms: int | None = Query(default=None),
               until_ms: int | None = Query(default=None),
               limit: int = Query(default=100, ge=1, le=500),
               engine: GovernanceEngine = Depends(_engine_dep),
               _: dict = Depends(require_roles(*AUDIT_READ_ROLES))):
    entries = store.list_audit(engine.conn, action=action, actor=actor,
                               object_type=object_type, object_id=object_id,
                               since_ms=since_ms, until_ms=until_ms,
                               limit=limit)
    return {"entries": entries}


@router.get("/audit/export", response_class=PlainTextResponse)
def audit_export(action: str | None = Query(default=None),
                 actor: str | None = Query(default=None),
                 engine: GovernanceEngine = Depends(_engine_dep),
                 identity: dict = Depends(require_roles("owner", "operator"))):
    """导出 CSV（标配能力）。导出操作本身记一条日志（设计稿 §9）。"""
    who, role = _actor(identity)
    store.insert_audit(engine.conn, actor=who, actor_role=role,
                       action="audit.export", object_type="audit",
                       object_id="export",
                       after={"action_filter": action, "actor_filter": actor},
                       created_at_ms=engine_mod.now_ms())
    engine.conn.commit()
    entries = store.list_audit(engine.conn, action=action, actor=actor,
                               limit=500)
    buf = io.StringIO()
    writer = csv.writer(buf)
    writer.writerow(["time_ms", "actor", "actor_role", "action",
                     "object_type", "object_id", "rule_id", "result",
                     "before", "after"])
    for e in entries:
        writer.writerow([e["created_at_ms"], e["actor"], e["actor_role"],
                         e["action"], e["object_type"], e["object_id"],
                         e["rule_id"], e["result"], e["before"], e["after"]])
    return PlainTextResponse(
        buf.getvalue(), media_type="text/csv; charset=utf-8",
        headers={"Content-Disposition":
                 "attachment; filename=marguerite-audit.csv"})


# ---------------------------------------------------------------- 个人中心：只读本人
@user_router.get("/records")
def my_records(identity: dict = Depends(current_identity),
               engine: GovernanceEngine = Depends(_engine_dep)):
    """我在设置里看到自己的全部处罚记录（条目、级别、原因、有效期、
    是否过期 / 已撤销）。只读，不写状态。"""
    user_id = identity["user"]["id"]
    return {
        "user_id": user_id,
        "trust_score": engine.trust_score(user_id),
        "active_strikes": engine.active_strikes(user_id),
        "penalty_records": engine.penalty_records(user_id),
        "reporter_accuracy": engine.reporter_accuracy(user_id),
    }


@user_router.get("/review")
def my_review_items(kind: str | None = Query(default=None),
                    identity: dict = Depends(current_identity),
                    engine: GovernanceEngine = Depends(_engine_dep)):
    """我提交的 Skill / Demo 与它们的状态（只读视图）。"""
    user_id = identity["user"]["id"]
    if kind is not None and kind not in ("skill", "demo"):
        raise ApiError(400, "BAD_KIND", "kind 只能是 skill 或 demo")
    return {"items": engine.list_by_author(user_id, kind=kind)}


@user_router.post("/review")
def submit_review_item(payload: SubmitItemInput,
                       identity: dict = Depends(current_identity),
                       engine: GovernanceEngine = Depends(_engine_dep)):
    """提交一个 Skill / Demo 进审核队列（草稿态；提交审核另调
    /submit，跑 L1 后进人工队列）。"""
    user_id = identity["user"]["id"]
    try:
        item = engine.submit_item(payload.kind, payload.title, user_id)
    except GovernanceError as exc:
        _raise(exc)
    return {"item": item}


@user_router.post("/review/{kind}/{item_id}/submit")
def submit_my_item(kind: Literal["skill", "demo"], item_id: str,
                   payload: L1Input | None = None,
                   identity: dict = Depends(current_identity),
                   engine: GovernanceEngine = Depends(_engine_dep)):
    """草稿 → 已提交，并记录一次 L1 四项核对（附证据；无证据拒绝）。

    L1 自动扫描代码尚未实现（H03）：现阶段由提交者附上真实核对的
    四项结果与证据；扫描器落地后由扫描器直接调本接口同一入口。
    """
    user_id = identity["user"]["id"]
    try:
        item = engine._get_item(item_id)
        if item["kind"] != kind:
            raise GovernanceError("KIND_MISMATCH", "审核对象类型与记录不符")
        out = engine.submit_for_review(item_id, user_id)
        if payload is not None:
            out = engine.l1_screen(item_id, payload.checks,
                                   evidence=payload.evidence)
    except GovernanceError as exc:
        _raise(exc)
    return {"item": out}


@user_router.post("/review/{kind}/{item_id}/report")
def report_my_item(kind: Literal["skill", "demo"], item_id: str,
                   payload: ReportInput,
                   identity: dict = Depends(current_identity),
                   engine: GovernanceEngine = Depends(_engine_dep)):
    """举报：四类（冒充官方 / 恶意代码 / 抄袭 / 引流）。举报 1 个工作日
    内响应（先冻结评分与排名，再复核）；举报准确率进信任分。"""
    user_id = identity["user"]["id"]
    try:
        report = engine.file_report(item_id, kind, payload.category,
                                    user_id, detail=payload.detail)
    except GovernanceError as exc:
        _raise(exc)
    return {"report": report}


@user_router.post("/review/{kind}/{item_id}/appeal")
def appeal_my_item(kind: Literal["skill", "demo"], item_id: str,
                   payload: AppealInput,
                   identity: dict = Depends(current_identity),
                   engine: GovernanceEngine = Depends(_engine_dep)):
    """申诉：钉到某一次处置记录上；由未参与首次处置的人复核，
    14 天内出结果；成功则记录清零。"""
    user_id = identity["user"]["id"]
    try:
        item = engine._get_item(item_id)
        if item["kind"] != kind:
            raise GovernanceError("KIND_MISMATCH", "审核对象类型与记录不符")
        appeal = engine.file_appeal("review_item", item_id, user_id,
                                    reason=payload.reason)
    except GovernanceError as exc:
        _raise(exc)
    return {"appeal": appeal}


# 让 require_admin 在本模块内被引用（后台写接口经 require_roles 间接使用）。
__all__ = ["router", "user_router", "require_admin"]
