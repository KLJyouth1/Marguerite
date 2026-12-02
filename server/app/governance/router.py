"""管控闭环规则引擎 —— FastAPI 路由。

后台端（``/api/v1/admin/*``）：路径与已上桥后台页面引用的接口名
逐字一致（review-skills.html / review-demos.html / audit.html /
users.html / user-detail.html 里写的 ``/api/v1/admin/...``），页面
不再调不存在的接口。
个人中心端（``/api/v1/account/governance/*``）：只返回本人数据，
不接受任何「查谁」的参数（与 ``account_api.py`` 同一约定）。

L1 自动扫描（D-08，2026-11-30）：服务端扫描器
``server/app/governance/l1scan.py`` 已落地——``POST
/review/{kind}/{item_id}/l1/scan`` 跑真实扫描（manifest 校验 +
密钥扫描 + 附带的测试报告核验），结果经 ``engine.run_l1_scan``
走同一 ``l1_screen`` 入口记录，失败直接拒、不进人工队列；
``GET /review/{kind}/{item_id}/l1`` 查历次扫描逐项详情。人工上报
入口 ``POST .../l1`` 保留：它只记录附证据的手工核对，不伪造扫描。

用户列表（D-06，2026-11-30）：``GET /users`` 读 ``mt_users``
（与多租户同一张表、同一库；只读，不写用户表），
``GET /users/{id}`` 读单用户 + 治理记录；邮箱仅所有者与管理员可见，
审核角色看到的邮箱为空（``email_hidden``）。删除用户（DELETE）
不在本引擎里：删号是不可逆操作，需 Noah 单独确认，见
implementation 文档；组织成员移除（billing 的
``DELETE /orgs/{id}/members/{user_id}``）只退群、不删号，
口径不同，不得冒充删号。

D-09 剩余后台路由（2026-12-02）：``GET /overview``（总览雷达）、
``GET /analytics``（数据看板）、``GET /finance`` +
``/finance/payouts`` + ``/finance/payouts/{id}/approve|reject`` +
``/finance/export``（财务）、``GET /orders`` + ``/orders/{id}`` +
``/orders/export``（订单）、``GET /flags`` + ``POST /flags/{key}``
（功能开关）、``GET /announcements`` + ``POST /announcements`` +
``POST /announcements/{id}/retract``（公告）、``GET /settings`` +
``POST /settings``（后台设置）、``GET /roles``（角色表）。
口径：只读 mt_* 表的真实记录；设计稿里有、迁移里没有的表
（mt_revenue_share_details / mt_reconciliations / mt_exceptions /
mt_settlements / mt_payments）不编造数据，分节报“未建表”；
mt_payouts 由迁移 014 首次建表，未迁移前相关路由报 501；
全站用量与分享漏斗无追踪数据源，字段返回 null 并注明原因；
金额只对 owner / operator 可见，reviewer 看到的金额字段为 null。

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
import json
import sqlite3
from datetime import datetime, timezone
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
from .l1scan import scan_manifest_json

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
    "BAD_STATUS": 400,
    "USER_NOT_FOUND": 404,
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


class L1ScanInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=False)
    # 二选一：manifest（已解析的 JSON 对象）或 manifest_text（JSON 文本，
    # 服务端解析；解析失败按 422 回绝，不猜测）。都不给时 Skill 视为
    # “未提供 manifest”（manifest_ok 失败）；Demo 不跑代码，可以不给。
    manifest: dict | None = None
    manifest_text: str | None = Field(default=None, max_length=200_000)
    # 提交附带的正文（SKILL.md / README 摘要等）：进密钥扫描，不入库原文。
    content: str = Field(default="", max_length=200_000)
    # 测试报告文本：tests_passed 只认报告里的通过标记，不跑测试。
    test_report: str | None = Field(default=None, max_length=200_000)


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


# ---------------------------------------------------------------- 后台：申诉队列
@router.get("/review/appeals")
def list_appeals(status: str | None = Query(default=None),
                 limit: int = Query(default=100, ge=1, le=200),
                 engine: GovernanceEngine = Depends(_engine_dep),
                 _: dict = Depends(require_roles(*REVIEW_ROLES))):
    """申诉队列（D-07）：行里带 appeal id，复核页就按这个 id 调 decide。

    注册在本文件 ``/review/{kind}/{item_id}`` 之前：否则 "appeals"
    会先撞上 kind 的 Literal 校验（422），到不了本路由。
    时限与换人复核不在本路由裁决：每行带 ``due_at_ms``（提交 +14 天），
    是否超期由调用方按当前时间算；换人复核由 ``decide_appeal`` 强制。
    """
    try:
        items = engine.list_appeals(status=status, limit=limit)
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


@router.post("/review/{kind}/{item_id}/l1/scan")
def review_l1_scan(kind: Literal["skill", "demo"], item_id: str,
                   payload: L1ScanInput,
                   engine: GovernanceEngine = Depends(_engine_dep),
                   identity: dict = Depends(require_roles(*REVIEW_ROLES))):
    """跑一次服务端 L1 自动扫描（D-08）：manifest 校验 + 密钥扫描 +
    附带的测试报告核验。结果走同一 ``l1_screen`` 入口记录：失败直接拒
    （``auto_rejected``），不进人工队列；草稿 / 已终审状态按
    ``INVALID_STATE`` 拒绝，不伪造一次扫描。响应里带逐项详情，存档在
    ``GET .../l1`` 里可查。"""
    manifest = payload.manifest
    if payload.manifest_text is not None:
        parsed = scan_manifest_json(payload.manifest_text)
        if not parsed["ok"]:
            raise ApiError(422, "BAD_MANIFEST_JSON", parsed["error"])
        manifest = parsed["manifest"]
    try:
        item = engine._get_item(item_id)
        if item["kind"] != kind:
            raise GovernanceError("KIND_MISMATCH", "审核对象类型与记录不符")
        out = engine.run_l1_scan(item_id, manifest=manifest,
                                 content=payload.content,
                                 test_report=payload.test_report)
    except GovernanceError as exc:
        _raise(exc)
    return out


@router.get("/review/{kind}/{item_id}/l1")
def review_l1_result(kind: Literal["skill", "demo"], item_id: str,
                     limit: int = Query(default=20, ge=1, le=50),
                     engine: GovernanceEngine = Depends(_engine_dep),
                     _: dict = Depends(require_roles(*REVIEW_ROLES))):
    """历次 L1 自动扫描的逐项详情（最新在前）+ 当前 l1_result。

    人工上报的核对不在这里：它只记在审计日志里（附证据），没有逐项
    扫描记录——两处来源不混记。
    """
    try:
        item = engine._get_item(item_id)
        if item["kind"] != kind:
            raise GovernanceError("KIND_MISMATCH", "审核对象类型与记录不符")
        scans = engine.get_l1_scans(item_id, limit=limit)
    except GovernanceError as exc:
        _raise(exc)
    return {"item": item, "scans": scans}


# ---------------------------------------------------------------- 后台：申诉复核
# 注意：本路由必须注册在通用 /review/{kind}/{item_id}/{action} 之前，
# 否则 "appeals" 先撞 kind 的 Literal 校验（422），申诉复核经 HTTP
# 永远调不通（D-07 实测抓到的桥上既有遮蔽 bug，2026-11-30 修复）。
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


# ---------------------------------------------------------------- 后台：用户列表
def _table_exists(connection: sqlite3.Connection, name: str) -> bool:
    row = connection.execute(
        "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?",
        (name,)).fetchone()
    return row is not None


def _user_columns(connection: sqlite3.Connection) -> set[str]:
    """mt_users 实际存在的列（001_init.sql 只有 8 列；display_name /
    avatar 由后续迁移补——列不存在时不查、不编造）。"""
    rows = connection.execute("PRAGMA table_info(mt_users)").fetchall()
    return {r[1] for r in rows}


def _like_escape(value: str) -> str:
    return (value.replace("\\", "\\\\").replace("%", "\\%")
            .replace("_", "\\_"))


def _user_public_row(row: sqlite3.Row, *, columns: set[str],
                     role: str | None, engine: GovernanceEngine) -> dict:
    """一行用户（读 mt_users + 治理聚合）。邮箱仅所有者与管理员可见：
    审核角色看到的 email 是 null（email_hidden: true），前端据此显示
    “仅所有者与管理员可见”，不猜邮箱。最后活跃没有来源：
    last_active_ms 恒为 null，前端显示“接口未返回该字段”，不编造。"""
    user_id = row["id"]
    strikes = engine.active_strikes(user_id)
    grade = None
    if strikes:
        grade = max((s["grade"] for s in strikes),
                    key=lambda g: rules.GRADE_ORDER.index(g))
    memberships: list[dict] = []
    if _table_exists(engine.conn, "mt_memberships"):
        for m in engine.conn.execute(
                "SELECT org_id, role FROM mt_memberships WHERE user_id=?"
                " ORDER BY org_id", (user_id,)).fetchall():
            memberships.append({"org_id": m[0], "role": m[1]})
    orders: int | None = None
    if _table_exists(engine.conn, "mt_orders"):
        orders = engine.conn.execute(
            "SELECT COUNT(*) FROM mt_orders WHERE user_id=?",
            (user_id,)).fetchone()[0]
    skills = engine.conn.execute(
        "SELECT COUNT(*) FROM gv_review_items"
        " WHERE author_id=? AND kind='skill'", (user_id,)).fetchone()[0]
    demos = engine.conn.execute(
        "SELECT COUNT(*) FROM gv_review_items"
        " WHERE author_id=? AND kind='demo'", (user_id,)).fetchone()[0]
    email_hidden = role == "reviewer"
    return {
        "id": user_id,
        "display_name": row["display_name"] if "display_name" in columns
                        else "",
        "email": None if email_hidden else row["email"],
        "email_hidden": email_hidden,
        "status": row["status"],
        "email_verified_at_ms": row["email_verified_at_ms"],
        "created_at_ms": row["created_at_ms"],
        "updated_at_ms": row["updated_at_ms"],
        "last_active_ms": None,
        "trust_score": engine.trust_score(user_id),
        "active_strike_count": len(strikes),
        "governance_grade": grade,
        "memberships": memberships,
        "related_counts": {"orders": orders, "skills": skills,
                           "demos": demos},
    }


@router.get("/users")
def list_users(q: str | None = Query(default=None, max_length=120),
               status: str | None = Query(default=None),
               limit: int = Query(default=50, ge=1, le=100),
               offset: int = Query(default=0, ge=0),
               engine: GovernanceEngine = Depends(_engine_dep),
               identity: dict = Depends(require_roles(*AUDIT_READ_ROLES))):
    """用户列表（D-06）：读 mt_users（多租户同一张表、同一库），分页；
    q 按邮箱 / 用户 id / 展示名模糊搜；status 只认 mt_users.status
    的 active / disabled（禁言 / 停用是治理处置，不是账号状态，
    在每行的 governance_grade 里看，不混进 status 筛选）。
    mt_users 表不存在（多租户迁移未跑）时报 501，不报 500、不返回空
    列表冒充“暂无用户”。"""
    if status is not None and status not in ("active", "disabled"):
        raise ApiError(400, "BAD_STATUS",
                       "status 只认 active / disabled（mt_users.status）")
    if not _table_exists(engine.conn, "mt_users"):
        raise ApiError(501, "USERS_TABLE_NOT_READY",
                       "用户表 mt_users 不存在：多租户迁移未跑，无法列用户")
    columns = _user_columns(engine.conn)
    where = ["1=1"]
    args: list = []
    if q:
        like = f"%{_like_escape(q.strip())}%"
        if "display_name" in columns:
            where.append("(email LIKE ? ESCAPE '\\' OR id LIKE ? ESCAPE '\\'"
                         " OR display_name LIKE ? ESCAPE '\\')")
            args.extend([like, like, like])
        else:
            where.append("(email LIKE ? ESCAPE '\\' OR id LIKE ? ESCAPE '\\')")
            args.extend([like, like])
    if status:
        where.append("status=?")
        args.append(status)
    where_sql = " AND ".join(where)
    total = engine.conn.execute(
        f"SELECT COUNT(*) FROM mt_users WHERE {where_sql}",
        args).fetchone()[0]
    select_cols = ("id, email, status, email_verified_at_ms,"
                   " created_at_ms, updated_at_ms")
    if "display_name" in columns:
        select_cols = ("id, display_name, email, status,"
                       " email_verified_at_ms, created_at_ms, updated_at_ms")
    rows = engine.conn.execute(
        f"SELECT {select_cols} FROM mt_users WHERE {where_sql}"
        " ORDER BY created_at_ms DESC, id DESC LIMIT ? OFFSET ?",
        (*args, limit, offset)).fetchall()
    _, role = _actor(identity)
    return {
        "users": [_user_public_row(r, columns=columns, role=role,
                                   engine=engine) for r in rows],
        "total": total, "limit": limit, "offset": offset,
    }


@router.get("/users/export", response_class=PlainTextResponse)
def users_export(engine: GovernanceEngine = Depends(_engine_dep),
                 identity: dict = Depends(require_roles("owner", "operator"))):
    """导出用户 CSV（D-06，口径与审计导出一致：owner / operator，
    导出本身记一条 users.export 审计日志；审核角色不可导出，
    也不在 CSV 里放邮箱以外的敏感字段）。注册在 /users/{user_id}
    之前，否则 "export" 会先撞上 user_id。"""
    if not _table_exists(engine.conn, "mt_users"):
        raise ApiError(501, "USERS_TABLE_NOT_READY",
                       "用户表 mt_users 不存在：多租户迁移未跑，无法导出")
    who, role = _actor(identity)
    store.insert_audit(engine.conn, actor=who, actor_role=role,
                       action="users.export", object_type="users",
                       object_id="export",
                       after={}, created_at_ms=engine_mod.now_ms())
    engine.conn.commit()
    columns = _user_columns(engine.conn)
    select_cols = ("id, email, status, created_at_ms")
    if "display_name" in columns:
        select_cols = "id, display_name, email, status, created_at_ms"
    rows = engine.conn.execute(
        f"SELECT {select_cols} FROM mt_users"
        " ORDER BY created_at_ms DESC, id DESC LIMIT 500").fetchall()
    buf = io.StringIO()
    writer = csv.writer(buf)
    writer.writerow(["user_id", "display_name", "email", "status",
                     "trust_score", "active_strikes", "created_at_ms"])
    for r in rows:
        user_id = r["id"]
        writer.writerow([
            user_id,
            r["display_name"] if "display_name" in columns else "",
            r["email"],
            r["status"],
            engine.trust_score(user_id),
            len(engine.active_strikes(user_id)),
            r["created_at_ms"],
        ])
    return PlainTextResponse(
        buf.getvalue(), media_type="text/csv; charset=utf-8",
        headers={"Content-Disposition":
                 "attachment; filename=marguerite-users.csv"})


@router.get("/users/{user_id}")
def user_detail(user_id: str,
                engine: GovernanceEngine = Depends(_engine_dep),
                identity: dict = Depends(require_roles(*AUDIT_READ_ROLES))):
    """单用户详情（D-06）：基本信息 + 治理记录 + 关联计数。
    关联对象的逐条列表接口（/orders、/works、/skills）未实现，
    本接口只给计数，不编造列表。"""
    if not _table_exists(engine.conn, "mt_users"):
        raise ApiError(501, "USERS_TABLE_NOT_READY",
                       "用户表 mt_users 不存在：多租户迁移未跑，无法读用户")
    columns = _user_columns(engine.conn)
    select_cols = ("id, email, status, email_verified_at_ms,"
                   " created_at_ms, updated_at_ms")
    if "display_name" in columns:
        select_cols = ("id, display_name, email, status,"
                       " email_verified_at_ms, created_at_ms, updated_at_ms")
    row = engine.conn.execute(
        f"SELECT {select_cols} FROM mt_users WHERE id=?",
        (user_id,)).fetchone()
    if row is None:
        raise ApiError(404, "USER_NOT_FOUND", f"用户不存在：{user_id}")
    _, role = _actor(identity)
    out = _user_public_row(row, columns=columns, role=role, engine=engine)
    out["active_strikes"] = engine.active_strikes(user_id)
    out["penalty_records"] = engine.penalty_records(user_id)
    out["reporter_accuracy"] = engine.reporter_accuracy(user_id)
    return out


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


# ---------------------------------------------------------------- D-09：剩余后台路由
# 路由按 website/admin 各页引用的接口名逐字落地（index / finance /
# orders 三页已同步改“已接通”，见各页源码）。数据口径见模块文档。
_DAY_MS = 86_400_000

_ORDER_STATUSES = ("created", "pending", "paid", "failed", "refunded")
_REVIEW_PENDING_STATES = ("submitted", "scanned", "pending_human")
_MONEY_ROLES = ("owner", "operator")
_PAYOUT_STATUSES = ("pending", "approved", "paying", "paid", "rejected", "failed")
_ANNOUNCEMENT_STATUSES = ("draft", "scheduled", "published", "retracted")

# 功能开关登记表（来源：website/admin/flags.html“三层开关”一节，逐字照搬）。
# 静态站无实时下发：enabled 存的是部署期期望态，下次发版生效，默认全关。
FLAG_REGISTRY = (
    {"key": "skill-garden-section", "name": "技能花圃分区", "layer": "公开面开关",
     "scope": "生态市场花圃分区是否公开"},
    {"key": "demo-featured", "name": "Demo 广场精选位", "layer": "具体能力开关",
     "scope": "官网首页轮换的精选位"},
    {"key": "beta-garden", "name": "内测花圃", "layer": "总开关",
     "scope": "内测花圃模块整体开 / 关"},
    {"key": "announcement-banner", "name": "公告横幅", "layer": "具体能力开关",
     "scope": "全站公告横幅是否展示"},
    {"key": "open-issues-vote", "name": "开放问题榜单投票", "layer": "具体能力开关",
     "scope": "开放问题榜单的投票入口"},
    {"key": "weekly-challenge", "name": "每周一题挑战", "layer": "具体能力开关",
     "scope": "每周一题挑战的发布与展示"},
)
_FLAG_KEYS = {f["key"] for f in FLAG_REGISTRY}

# 后台设置可写白名单（只接受非敏感配置；密钥、证书、token 类一律拒收，
# 见 _settings_validate）。商户号只存不回显。
_SETTINGS_WRITABLE = {
    "payment_channels.wechat_pay.merchant_id",
    "payment_channels.alipay.merchant_id",
    "payout.threshold_minor",
}
_SECRET_LIKE = ("secret", "api_key", "apikey", "cert", "password", "passwd",
                "private", "token", "credential")


def _money_visible(role: str | None) -> bool:
    """金额是否对当前角色可见：只有 owner / operator（财务 / 只读角色
    在服务端代码里尚不存在，见模块文档）。"""
    return role in _MONEY_ROLES


def _count_or_none(connection: sqlite3.Connection, table: str,
                   where: str = "1=1", args: tuple = ()) -> int | None:
    """表不存在返回 None（调用方据此报分节“未建表”），否则返回计数。"""
    if not _table_exists(connection, table):
        return None
    return connection.execute(
        f"SELECT COUNT(*) FROM {table} WHERE {where}", args).fetchone()[0]


def _sum_or_none(connection: sqlite3.Connection, table: str, column: str,
                 where: str = "1=1", args: tuple = ()) -> int | None:
    """表不存在返回 None，否则返回求和（无行时为 0）。"""
    if not _table_exists(connection, table):
        return None
    return connection.execute(
        f"SELECT COALESCE(SUM({column}), 0) FROM {table} WHERE {where}",
        args).fetchone()[0]


def _day_labels(now_ms: int, days: int) -> list[str]:
    """窗口内每天的 UTC 日期（YYYY-MM-DD），用于零填充；锚在今天。

    末日 = 今天，首日 = 今天 - days + 1。查询窗口仍是
    [now - days*DAY, now]，首日桶天然是局部（since 之前的行已被 WHERE 排除）。
    """
    last_day = now_ms // _DAY_MS
    first_day = last_day - days + 1
    return [datetime.fromtimestamp((first_day + i) * 86400,
                                   tz=timezone.utc).date().isoformat()
            for i in range(days)]


def _daily_counts(connection: sqlite3.Connection, table: str, date_col: str,
                  since_ms: int, days: int, now_ms: int, where: str = "1=1",
                  args: tuple = ()) -> list[dict] | None:
    """按 UTC 天计数的零填充序列；表不存在返回 None。"""
    if not _table_exists(connection, table):
        return None
    rows = connection.execute(
        f"SELECT {date_col} / 86400000 AS day, COUNT(*) AS n FROM {table} "
        f"WHERE {date_col} >= ? AND {where} GROUP BY day ORDER BY day",
        (since_ms, *args)).fetchall()
    by_day = {r[0]: r[1] for r in rows}
    labels = _day_labels(now_ms, days)
    first_day = now_ms // _DAY_MS - days + 1
    return [{"date": label, "count": by_day.get(first_day + i, 0)}
            for i, label in enumerate(labels)]


def _daily_sums(connection: sqlite3.Connection, table: str, sum_col: str,
                date_col: str, since_ms: int, days: int, now_ms: int,
                where: str = "1=1", args: tuple = ()) -> list[dict] | None:
    """按 UTC 天求和的零填充序列；表不存在返回 None。"""
    if not _table_exists(connection, table):
        return None
    rows = connection.execute(
        f"SELECT {date_col} / 86400000 AS day, COALESCE(SUM({sum_col}), 0) "
        f"AS n FROM {table} WHERE {date_col} >= ? AND {where} "
        f"GROUP BY day ORDER BY day",
        (since_ms, *args)).fetchall()
    by_day = {r[0]: r[1] for r in rows}
    labels = _day_labels(now_ms, days)
    first_day = now_ms // _DAY_MS - days + 1
    return [{"date": label, "sum_minor": by_day.get(first_day + i, 0)}
            for i, label in enumerate(labels)]


# ---------------------------------------------------------------- 后台：总览雷达
@router.get("/overview")
def admin_overview(engine: GovernanceEngine = Depends(_engine_dep),
                   identity: dict = Depends(require_roles(*AUDIT_READ_ROLES))):
    """总览雷达（D-09）：待审计数、举报计数、待结算计数、飞轮指标汇总。

    每节自带 available：表未建（迁移未跑）时该节报 unavailable + 原因，
    不返回空列表冒充“暂无数据”，也不让一节缺失拖垮整页。金额只对
    owner / operator 可见；reviewer 看到的金额与结算明细字段为 null
    （页面“审核角色不可见金额与结算明细”口径由接口本身执行）。
    全站用量与分享漏斗无追踪数据源，字段恒为 null 并注明原因。
    """
    conn = engine.conn
    now = engine_mod.now_ms()
    _, role = _actor(identity)
    money_ok = _money_visible(role)

    pending_states = ", ".join(f"'{s}'" for s in _REVIEW_PENDING_STATES)
    pending_skills = _count_or_none(
        conn, "gv_review_items",
        f"kind='skill' AND state IN ({pending_states})")
    pending_demos = _count_or_none(
        conn, "gv_review_items",
        f"kind='demo' AND state IN ({pending_states})")
    pending_reports = _count_or_none(conn, "gv_reports", "status='pending'")
    open_appeals = _count_or_none(conn, "gv_appeals", "status='open'")

    users_total = _count_or_none(conn, "mt_users")
    users_new_7d = None
    if users_total is not None:
        users_new_7d = conn.execute(
            "SELECT COUNT(*) FROM mt_users WHERE created_at_ms >= ?",
            (now - 7 * _DAY_MS,)).fetchone()[0]

    orders_total = _count_or_none(conn, "mt_orders")
    order_status: dict[str, int] = {}
    paid_count = None
    if orders_total is not None:
        for row in conn.execute(
                "SELECT status, COUNT(*) AS n FROM mt_orders GROUP BY status"
                ).fetchall():
            order_status[row[0]] = row[1]
        paid_count = order_status.get("paid", 0)

    gross_paid = _sum_or_none(conn, "mt_orders", "amount_minor", "status='paid'")
    refunds_pending = _sum_or_none(conn, "mt_refunds", "amount_minor",
                                   "status='pending'")
    payouts_pending_n = _count_or_none(conn, "mt_payouts", "status='pending'")
    payouts_pending_minor = _sum_or_none(conn, "mt_payouts", "amount_minor",
                                         "status='pending'")

    alerts: list[dict] = []
    overdue_reports = _count_or_none(
        conn, "gv_reports",
        "status='pending' AND created_at_ms < ?", (now - _DAY_MS,))
    if overdue_reports:
        alerts.append({"type": "report_overdue", "count": overdue_reports,
                       "detail": "待处理举报超过 24 小时未响应"
                                 "（1 个工作日口径近似为 24 小时）"})
    due_appeals = _count_or_none(
        conn, "gv_appeals",
        "status='open' AND due_at_ms <= ?", (now + 3 * _DAY_MS,))
    if due_appeals:
        alerts.append({"type": "appeal_due_soon", "count": due_appeals,
                       "detail": "申诉复核时限（14 天）3 天内到期"})
    failed_payments = _count_or_none(
        conn, "mt_payment_events",
        "event_type='failed' AND received_at_ms >= ?", (now - 7 * _DAY_MS,))
    if failed_payments:
        alerts.append({"type": "failed_payments_7d", "count": failed_payments,
                       "detail": "近 7 天失败付款事件"})
    pending_refund_n = _count_or_none(conn, "mt_refunds", "status='pending'")
    if pending_refund_n:
        alerts.append({"type": "refunds_pending", "count": pending_refund_n,
                       "detail": "待处理退款"})

    return {
        "review": {
            "pending_skills": pending_skills,
            "pending_demos": pending_demos,
            "pending_reports": pending_reports,
            "open_appeals": open_appeals,
        },
        "users": {
            "available": users_total is not None,
            "total": users_total,
            "new_7d": users_new_7d,
            "reason": None if users_total is not None
                      else "用户表 mt_users 不存在：多租户迁移未跑",
        },
        "orders": {
            "available": orders_total is not None,
            "total": orders_total,
            "by_status": order_status or None,
            "paid_count": paid_count,
            "reason": None if orders_total is not None
                      else "订单表 mt_orders 不存在：多租户迁移未跑",
        },
        "money": {
            "available_for_role": money_ok,
            "gross_paid_minor": gross_paid if money_ok else None,
            "pending_refunds_minor": refunds_pending if money_ok else None,
            "pending_payouts_minor": payouts_pending_minor if money_ok else None,
            "reason": None if money_ok else "金额与结算明细仅所有者 / 管理员可见",
        },
        "finance_counts": {
            "available_for_role": money_ok,
            "pending_payouts": payouts_pending_n if money_ok else None,
            "pending_refunds": pending_refund_n if money_ok else None,
            "reason": None if money_ok else "结算明细仅所有者 / 管理员可见",
        },
        "usage": {
            "available": False,
            "value": None,
            "reason": "管理员汇总口径待确认：GET /api/v1/account/usage 是用户自看口径，不能直接当全站用量",
        },
        "flywheel": {
            "available": False,
            "value": None,
            "reason": "无分享点击追踪数据源：分享链接点击 → 注册 → 安装 → 首个作品无埋点",
        },
        "alerts": alerts,
    }


# ---------------------------------------------------------------- 后台：数据看板
@router.get("/analytics")
def admin_analytics(days: int = Query(default=30, ge=1, le=90),
                    engine: GovernanceEngine = Depends(_engine_dep),
                    identity: dict = Depends(require_roles(*AUDIT_READ_ROLES))):
    """数据看板（D-09）：集市内容净增长、成交额与订阅数、新品区、上升榜。

    每节自带 available；无数据源的卡片（近 5 分钟实时访客、并发占用、
    分享链接转化 / 渠道转化）字段恒为 null 并注明原因，不编造曲线。
    上升榜按窗口内审核事件数排（增速代理指标），不按总量排。
    金额序列只对 owner / operator 返回；reviewer 看到的金额序列为 null。
    """
    conn = engine.conn
    now = engine_mod.now_ms()
    since_ms = now - days * _DAY_MS
    _, role = _actor(identity)
    money_ok = _money_visible(role)

    users_series = _daily_counts(conn, "mt_users", "created_at_ms",
                                 since_ms, days, now)
    orders_series = _daily_counts(conn, "mt_orders", "created_at_ms",
                                  since_ms, days, now)
    revenue_series = _daily_sums(conn, "mt_orders", "amount_minor",
                                 "COALESCE(paid_at_ms, created_at_ms)",
                                 since_ms, days, now, "status='paid'")
    submitted_series = _daily_counts(conn, "gv_review_items", "created_at_ms",
                                     since_ms, days, now)
    removed_series = _daily_counts(conn, "gv_review_events", "created_at_ms",
                                   since_ms, days, now, "action='remove'")
    entitlements_series = _daily_counts(conn, "mt_entitlements",
                                        "created_at_ms", since_ms, days, now)

    content_growth = None
    if submitted_series is not None and removed_series is not None:
        per_day = [{"date": s["date"], "submitted": s["count"],
                    "removed": r["count"], "net": s["count"] - r["count"]}
                   for s, r in zip(submitted_series, removed_series)]
        content_growth = {
            "per_day": per_day,
            "totals": {
                "submitted": sum(d["submitted"] for d in per_day),
                "removed": sum(d["removed"] for d in per_day),
                "net": sum(d["net"] for d in per_day),
            },
        }

    new_items: list[dict] = []
    if _table_exists(conn, "gv_review_items"):
        for row in conn.execute(
                "SELECT id, kind, title, author_id, state, created_at_ms"
                " FROM gv_review_items WHERE created_at_ms >= ?"
                " ORDER BY created_at_ms DESC, id DESC LIMIT 20",
                (now - 30 * _DAY_MS,)).fetchall():
            new_items.append({"id": row[0], "kind": row[1], "title": row[2],
                              "author_id": row[3], "state": row[4],
                              "created_at_ms": row[5]})

    rising: list[dict] = []
    if _table_exists(conn, "gv_review_events"):
        for row in conn.execute(
                "SELECT e.item_id, i.kind, i.title, COUNT(*) AS n"
                " FROM gv_review_events e JOIN gv_review_items i"
                " ON i.id = e.item_id WHERE e.created_at_ms >= ?"
                " GROUP BY e.item_id, i.kind, i.title"
                " ORDER BY n DESC, e.item_id LIMIT 10",
                (since_ms,)).fetchall():
            rising.append({"item_id": row[0], "kind": row[1], "title": row[2],
                           "events_in_window": row[3]})

    active_entitlements = _count_or_none(conn, "mt_entitlements",
                                         "status='active'")
    active_trials = _count_or_none(conn, "mt_trials", "status='active'")

    return {
        "days": days,
        "since_ms": since_ms,
        "series": {
            "users": users_series,
            "orders": orders_series,
            "revenue_paid_minor": revenue_series if money_ok else None,
            "review_submitted": submitted_series,
            "review_removed": removed_series,
            "entitlements_new": entitlements_series,
        },
        "content_growth": content_growth,
        "new_items": new_items,
        "rising": {
            "items": rising,
            "metric": "窗口内审核事件数（增速代理指标，不按总量排）",
        },
        "subscriptions": {
            "active_entitlements": active_entitlements,
            "active_trials": active_trials,
        },
        "realtime_visitors": {
            "available": False, "value": None,
            "reason": "无实时访客统计管道（静态站无埋点）",
        },
        "concurrency": {
            "available": False, "value": None,
            "reason": "并发占用未持久化，无数据源",
        },
        "share_funnel": {
            "available": False, "value": None,
            "reason": "无分享点击追踪数据源：分享链接点击 → 注册 → 安装 → 首个作品无埋点",
        },
        "money_hidden_for_role": not money_ok,
    }


# ---------------------------------------------------------------- 后台：财务总览
class PayoutRejectInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    reason: str = Field(min_length=1, max_length=500)


def _payout_row(row: sqlite3.Row) -> dict:
    """一行提现申请（只含后四位与掩码，完整卡号与身份证号永不入库）。"""
    return {
        "id": row["id"], "user_id": row["user_id"], "org_id": row["org_id"],
        "amount_minor": row["amount_minor"], "fee_minor": row["fee_minor"],
        "net_minor": row["net_minor"], "status": row["status"],
        "bank_last4": row["bank_last4"], "realname_mask": row["realname_mask"],
        "reason": row["reason"], "decided_by": row["decided_by"],
        "decided_at_ms": row["decided_at_ms"], "paid_at_ms": row["paid_at_ms"],
        "created_at_ms": row["created_at_ms"],
        "updated_at_ms": row["updated_at_ms"],
    }


@router.get("/finance")
def admin_finance(engine: GovernanceEngine = Depends(_engine_dep),
                  identity: dict = Depends(require_roles("owner", "operator"))):
    """财务总览（D-09）：流水 / 订阅 / 结算 / 对账 / 提现。

    每节自带 available。设计稿里有、迁移里没有的表
    （mt_revenue_share_details / mt_reconciliations / mt_exceptions /
    mt_settlements / mt_payments）不编造数字，该节报 unavailable +
    原因。公司对公账户余额无银行对账数据源，恒为 null。
    渠道（微信支付 / 支付宝）无真实商户数据，恒为 not_connected。
    """
    conn = engine.conn

    ledger_total = _count_or_none(conn, "mt_ledger_entries")
    ledger_credit = _sum_or_none(conn, "mt_ledger_entries", "amount_minor",
                                 "direction='credit'")
    ledger_debit = _sum_or_none(conn, "mt_ledger_entries", "amount_minor",
                                "direction='debit'")
    ledger_latest: list[dict] = []
    if ledger_total is not None:
        for row in conn.execute(
                "SELECT id, account_id, direction, amount_minor, currency,"
                " reason, source_type, source_id, created_at_ms"
                " FROM mt_ledger_entries"
                " ORDER BY created_at_ms DESC, id DESC LIMIT 10").fetchall():
            ledger_latest.append({
                "id": row[0], "account_id": row[1], "direction": row[2],
                "amount_minor": row[3], "currency": row[4], "reason": row[5],
                "source_type": row[6], "source_id": row[7],
                "created_at_ms": row[8]})

    credits_by_kind: dict[str, int] = {}
    credits_available = _table_exists(conn, "mt_credit_ledger")
    if credits_available:
        for row in conn.execute(
                "SELECT kind, COALESCE(SUM(delta), 0) AS n"
                " FROM mt_credit_ledger GROUP BY kind").fetchall():
            credits_by_kind[row[0]] = row[1]

    orders_total = _count_or_none(conn, "mt_orders")
    paid_n = _count_or_none(conn, "mt_orders", "status='paid'")
    gross_paid = _sum_or_none(conn, "mt_orders", "amount_minor",
                              "status='paid'")
    refunds_ok = _sum_or_none(conn, "mt_refunds", "amount_minor",
                              "status='succeeded'")
    refunds_pending_minor = _sum_or_none(conn, "mt_refunds", "amount_minor",
                                         "status='pending'")
    refunds_pending_n = _count_or_none(conn, "mt_refunds", "status='pending'")
    liability = _sum_or_none(conn, "mt_accounts", "balance_minor",
                             "owner_type='org'")

    active_entitlements = _count_or_none(conn, "mt_entitlements",
                                         "status='active'")
    active_trials = _count_or_none(conn, "mt_trials", "status='active'")

    payouts_total = _count_or_none(conn, "mt_payouts")
    payouts_by_status: dict[str, int] = {}
    payouts_pending_minor = None
    if payouts_total is not None:
        for row in conn.execute(
                "SELECT status, COUNT(*) AS n FROM mt_payouts GROUP BY status"
                ).fetchall():
            payouts_by_status[row[0]] = row[1]
        payouts_pending_minor = _sum_or_none(conn, "mt_payouts",
                                             "amount_minor", "status='pending'")

    return {
        "ledger": {
            "available": ledger_total is not None,
            "entries_total": ledger_total,
            "total_credit_minor": ledger_credit,
            "total_debit_minor": ledger_debit,
            "latest": ledger_latest,
            "reason": None if ledger_total is not None
                      else "账本表 mt_ledger_entries 不存在：迁移 002 未跑",
        },
        "credits": {
            "available": credits_available,
            "by_kind": credits_by_kind,
            "reason": None if credits_available
                      else "积分账本表 mt_credit_ledger 不存在：迁移 011 未跑",
        },
        "orders_money": {
            "available": orders_total is not None,
            "total_orders": orders_total,
            "paid_orders": paid_n,
            "gross_paid_minor": gross_paid,
            "refunds_succeeded_minor": refunds_ok,
            "refunds_pending_minor": refunds_pending_minor,
            "pending_refunds": refunds_pending_n,
            "accounts_liability_minor": liability,
            "reason": None if orders_total is not None
                      else "订单表 mt_orders 不存在：多租户迁移未跑",
        },
        "subscriptions": {
            "available": active_entitlements is not None,
            "active_entitlements": active_entitlements,
            "active_trials": active_trials,
            "reason": None if active_entitlements is not None
                      else "权益表 mt_entitlements 不存在：多租户迁移未跑",
        },
        "payouts": {
            "available": payouts_total is not None,
            "total": payouts_total,
            "by_status": payouts_by_status or None,
            "pending_minor": payouts_pending_minor,
            "reason": None if payouts_total is not None
                      else "提现表 mt_payouts 不存在：迁移 014 未跑",
        },
        "settlements": {
            "available": False,
            "reason": "结算表明细表 mt_revenue_share_details 与月结单 mt_settlements 未建"
                      "（财务设计稿表，迁移待补）；分成按次成交立即拆分的规则见财务系统设计稿",
        },
        "reconciliation": {
            "available": False,
            "reason": "对账表 mt_reconciliations / mt_exceptions 未建"
                      "（财务设计稿表，迁移待补）",
            "existing_source": "/api/admin/billing/reconcile",
        },
        "channels": {
            "wechat_pay": {"status": "not_connected"},
            "alipay": {"status": "not_connected"},
            "note": "无真实商户数据",
        },
        "corporate_account_balance": {
            "available": False,
            "value_minor": None,
            "reason": "无银行对账数据源",
        },
        "accounting": {
            "entity": "公司",
            "settlement_account": "公司对公账户",
            "source": "Noah 2026-11-30 已定",
        },
    }


@router.get("/finance/payouts")
def list_payouts(status: str | None = Query(default=None),
                 limit: int = Query(default=50, ge=1, le=100),
                 offset: int = Query(default=0, ge=0),
                 engine: GovernanceEngine = Depends(_engine_dep),
                 identity: dict = Depends(require_roles("owner", "operator"))):
    """提现申请列表（D-09）：申请人、金额、申请时间、状态、打款状态。"""
    if status is not None and status not in _PAYOUT_STATUSES:
        raise ApiError(400, "BAD_STATUS",
                       f"status 只认 {', '.join(_PAYOUT_STATUSES)}")
    if not _table_exists(engine.conn, "mt_payouts"):
        raise ApiError(501, "PAYOUTS_TABLE_NOT_READY",
                       "提现表 mt_payouts 不存在：迁移 014 未跑，无法列提现申请")
    where = "1=1"
    args: list = []
    if status:
        where += " AND status=?"
        args.append(status)
    total = engine.conn.execute(
        f"SELECT COUNT(*) FROM mt_payouts WHERE {where}", args).fetchone()[0]
    rows = engine.conn.execute(
        f"SELECT * FROM mt_payouts WHERE {where}"
        " ORDER BY created_at_ms DESC, id DESC LIMIT ? OFFSET ?",
        (*args, limit, offset)).fetchall()
    return {"payouts": [_payout_row(r) for r in rows],
            "total": total, "limit": limit, "offset": offset}


@router.post("/finance/payouts/{payout_id}/approve")
def approve_payout(payout_id: str,
                   engine: GovernanceEngine = Depends(_engine_dep),
                   identity: dict = Depends(require_roles("owner", "operator"))):
    """通过提现申请（D-09）：pending → approved，记审计日志。

    打款由公司对公账户线下出款；paying / paid 状态登记接口本次未实现，
    响应里写明下一步，不冒充已打款。
    """
    if not _table_exists(engine.conn, "mt_payouts"):
        raise ApiError(501, "PAYOUTS_TABLE_NOT_READY",
                       "提现表 mt_payouts 不存在：迁移 014 未跑，无法审批")
    actor, role = _actor(identity)
    row = engine.conn.execute(
        "SELECT * FROM mt_payouts WHERE id=?", (payout_id,)).fetchone()
    if row is None:
        raise ApiError(404, "PAYOUT_NOT_FOUND", f"提现申请不存在：{payout_id}")
    if row["status"] != "pending":
        raise ApiError(409, "INVALID_STATE",
                       f"提现单当前状态 {row['status']}，只有 pending 可审批")
    now = engine_mod.now_ms()
    engine.conn.execute(
        "UPDATE mt_payouts SET status='approved', decided_by=?,"
        " decided_at_ms=?, updated_at_ms=? WHERE id=?",
        (actor, now, now, payout_id))
    engine._audit(actor=actor, actor_role=role, action="finance.payout.approve",
                  object_type="payout", object_id=payout_id,
                  before={"status": "pending"}, after={"status": "approved"})
    engine.conn.commit()
    out = _payout_row(engine.conn.execute(
        "SELECT * FROM mt_payouts WHERE id=?", (payout_id,)).fetchone())
    out["next"] = ("打款由公司对公账户线下出款；paying / paid 状态登记接口"
                   "本次未实现，出款后需后续接口或人工登记")
    return {"payout": out}


@router.post("/finance/payouts/{payout_id}/reject")
def reject_payout(payout_id: str, payload: PayoutRejectInput,
                  engine: GovernanceEngine = Depends(_engine_dep),
                  identity: dict = Depends(require_roles("owner", "operator"))):
    """驳回提现申请（D-09）：pending → rejected，理由必填，记审计日志。"""
    if not _table_exists(engine.conn, "mt_payouts"):
        raise ApiError(501, "PAYOUTS_TABLE_NOT_READY",
                       "提现表 mt_payouts 不存在：迁移 014 未跑，无法审批")
    actor, role = _actor(identity)
    row = engine.conn.execute(
        "SELECT * FROM mt_payouts WHERE id=?", (payout_id,)).fetchone()
    if row is None:
        raise ApiError(404, "PAYOUT_NOT_FOUND", f"提现申请不存在：{payout_id}")
    if row["status"] != "pending":
        raise ApiError(409, "INVALID_STATE",
                       f"提现单当前状态 {row['status']}，只有 pending 可驳回")
    now = engine_mod.now_ms()
    engine.conn.execute(
        "UPDATE mt_payouts SET status='rejected', reason=?, decided_by=?,"
        " decided_at_ms=?, updated_at_ms=? WHERE id=?",
        (payload.reason, actor, now, now, payout_id))
    engine._audit(actor=actor, actor_role=role, action="finance.payout.reject",
                  object_type="payout", object_id=payout_id,
                  before={"status": "pending"},
                  after={"status": "rejected", "reason": payload.reason})
    engine.conn.commit()
    return {"payout": _payout_row(engine.conn.execute(
        "SELECT * FROM mt_payouts WHERE id=?", (payout_id,)).fetchone())}


@router.get("/finance/export", response_class=PlainTextResponse)
def finance_export(engine: GovernanceEngine = Depends(_engine_dep),
                   identity: dict = Depends(require_roles("owner", "operator"))):
    """导出对账 CSV（D-09）：订单—支付事件—退款三方勾稽输入。

    对账差异表 mt_reconciliations 未建，本导出给的是勾稽输入
    （每单的支付事件数与已成功退款合计），不是已平的对账单。
    导出本身记一条 finance.export 审计日志。
    """
    for table in ("mt_orders", "mt_payment_events", "mt_refunds"):
        if not _table_exists(engine.conn, table):
            raise ApiError(501, "FINANCE_TABLE_NOT_READY",
                           f"对账导出依赖的表 {table} 不存在：迁移未跑")
    who, role = _actor(identity)
    store.insert_audit(engine.conn, actor=who, actor_role=role,
                       action="finance.export", object_type="finance",
                       object_id="export", after={},
                       created_at_ms=engine_mod.now_ms())
    engine.conn.commit()
    rows = engine.conn.execute(
        "SELECT o.id, o.user_id, o.plan_code, o.amount_minor, o.currency,"
        " o.provider, o.status, o.paid_at_ms,"
        " (SELECT COUNT(*) FROM mt_payment_events e WHERE e.order_id=o.id)"
        " AS payment_events,"
        " (SELECT COALESCE(SUM(amount_minor), 0) FROM mt_refunds r"
        "  WHERE r.order_id=o.id AND r.status='succeeded') AS refunded_minor"
        " FROM mt_orders o ORDER BY o.created_at_ms DESC, o.id DESC"
        " LIMIT 500").fetchall()
    buf = io.StringIO()
    writer = csv.writer(buf)
    writer.writerow(["order_id", "user_id", "plan_code", "amount_minor",
                     "currency", "provider", "status", "paid_at_ms",
                     "payment_events", "refunded_minor"])
    for r in rows:
        writer.writerow([r[0], r[1], r[2], r[3], r[4], r[5], r[6], r[7],
                         r[8], r[9]])
    return PlainTextResponse(
        buf.getvalue(), media_type="text/csv; charset=utf-8",
        headers={"Content-Disposition":
                 "attachment; filename=marguerite-finance-reconcile.csv"})


# ---------------------------------------------------------------- 后台：订单
_ORDER_ROW_COLS = (
    "id, org_id, user_id, plan_code, amount_minor, currency, provider,"
    " status, created_at_ms, updated_at_ms, paid_at_ms, refunded_at_ms"
)


def _order_row(row: sqlite3.Row, *, money_ok: bool) -> dict:
    """一行订单（不含 plan_snapshot_json 等大字段；reviewer 看不到金额）。"""
    return {
        "id": row["id"], "org_id": row["org_id"], "user_id": row["user_id"],
        "plan_code": row["plan_code"],
        "amount_minor": row["amount_minor"] if money_ok else None,
        "currency": row["currency"], "provider": row["provider"],
        "status": row["status"], "created_at_ms": row["created_at_ms"],
        "updated_at_ms": row["updated_at_ms"],
        "paid_at_ms": row["paid_at_ms"], "refunded_at_ms": row["refunded_at_ms"],
    }


@router.get("/orders")
def admin_list_orders(status: str | None = Query(default=None),
                      provider: str | None = Query(default=None),
                      plan_code: str | None = Query(default=None),
                      since_ms: int | None = Query(default=None),
                      until_ms: int | None = Query(default=None),
                      limit: int = Query(default=50, ge=1, le=100),
                      offset: int = Query(default=0, ge=0),
                      engine: GovernanceEngine = Depends(_engine_dep),
                      identity: dict = Depends(require_roles(*AUDIT_READ_ROLES))):
    """订单列表（D-09）：造血两条线（Pro 订阅、集市抽成）的订单。

    品类筛选用 plan_code（订单表无“品类”列，品类即计划编码，见 mt_plans）。
    reviewer 看不到金额（amount_minor 为 null）。
    """
    if status is not None and status not in _ORDER_STATUSES:
        raise ApiError(400, "BAD_STATUS",
                       f"status 只认 {', '.join(_ORDER_STATUSES)}")
    if provider is not None and provider not in (
            "sandbox", "wechat", "alipay", "stripe"):
        raise ApiError(400, "BAD_PROVIDER",
                       "provider 只认 sandbox / wechat / alipay / stripe")
    if not _table_exists(engine.conn, "mt_orders"):
        raise ApiError(501, "ORDERS_TABLE_NOT_READY",
                       "订单表 mt_orders 不存在：多租户迁移未跑，无法列订单")
    _, role = _actor(identity)
    money_ok = _money_visible(role)
    where = ["1=1"]
    args: list = []
    if status:
        where.append("status=?")
        args.append(status)
    if provider:
        where.append("provider=?")
        args.append(provider)
    if plan_code:
        where.append("plan_code=?")
        args.append(plan_code)
    if since_ms is not None:
        where.append("created_at_ms>=?")
        args.append(since_ms)
    if until_ms is not None:
        where.append("created_at_ms<=?")
        args.append(until_ms)
    where_sql = " AND ".join(where)
    total = engine.conn.execute(
        f"SELECT COUNT(*) FROM mt_orders WHERE {where_sql}", args).fetchone()[0]
    rows = engine.conn.execute(
        f"SELECT {_ORDER_ROW_COLS} FROM mt_orders WHERE {where_sql}"
        " ORDER BY created_at_ms DESC, id DESC LIMIT ? OFFSET ?",
        (*args, limit, offset)).fetchall()
    return {"orders": [_order_row(r, money_ok=money_ok) for r in rows],
            "total": total, "limit": limit, "offset": offset,
            "amount_hidden_for_role": not money_ok}


@router.get("/orders/export", response_class=PlainTextResponse)
def admin_orders_export(status: str | None = Query(default=None),
                        provider: str | None = Query(default=None),
                        plan_code: str | None = Query(default=None),
                        engine: GovernanceEngine = Depends(_engine_dep),
                        identity: dict = Depends(require_roles("owner", "operator"))):
    """导出订单 CSV（D-09）：同列表筛选，上限 500 行；导出记审计日志。
    注册在 /orders/{order_id} 之前，否则 "export" 会先撞上 order_id。
    """
    if status is not None and status not in _ORDER_STATUSES:
        raise ApiError(400, "BAD_STATUS",
                       f"status 只认 {', '.join(_ORDER_STATUSES)}")
    if provider is not None and provider not in (
            "sandbox", "wechat", "alipay", "stripe"):
        raise ApiError(400, "BAD_PROVIDER",
                       "provider 只认 sandbox / wechat / alipay / stripe")
    if not _table_exists(engine.conn, "mt_orders"):
        raise ApiError(501, "ORDERS_TABLE_NOT_READY",
                       "订单表 mt_orders 不存在：多租户迁移未跑，无法导出")
    who, role = _actor(identity)
    store.insert_audit(engine.conn, actor=who, actor_role=role,
                       action="orders.export", object_type="orders",
                       object_id="export", after={},
                       created_at_ms=engine_mod.now_ms())
    engine.conn.commit()
    where = ["1=1"]
    args: list = []
    if status:
        where.append("status=?")
        args.append(status)
    if provider:
        where.append("provider=?")
        args.append(provider)
    if plan_code:
        where.append("plan_code=?")
        args.append(plan_code)
    where_sql = " AND ".join(where)
    rows = engine.conn.execute(
        f"SELECT {_ORDER_ROW_COLS} FROM mt_orders WHERE {where_sql}"
        " ORDER BY created_at_ms DESC, id DESC LIMIT 500", args).fetchall()
    buf = io.StringIO()
    writer = csv.writer(buf)
    writer.writerow(["order_id", "org_id", "user_id", "plan_code",
                     "amount_minor", "currency", "provider", "status",
                     "created_at_ms", "paid_at_ms", "refunded_at_ms"])
    for r in rows:
        writer.writerow([r[0], r[1], r[2], r[3], r[4], r[5], r[6], r[7],
                         r[8], r[9], r[10]])
    return PlainTextResponse(
        buf.getvalue(), media_type="text/csv; charset=utf-8",
        headers={"Content-Disposition":
                 "attachment; filename=marguerite-orders.csv"})


@router.get("/orders/{order_id}")
def admin_order_detail(order_id: str,
                       engine: GovernanceEngine = Depends(_engine_dep),
                       identity: dict = Depends(require_roles(*AUDIT_READ_ROLES))):
    """订单详情（D-09）：订单 + 状态变迁 + 支付事件 + 收据 + 退款 +
    优惠券核销。关联表未建时该节为空列表，并在 missing_tables 里注明，
    不编造。reviewer 看不到金额。
    """
    if not _table_exists(engine.conn, "mt_orders"):
        raise ApiError(501, "ORDERS_TABLE_NOT_READY",
                       "订单表 mt_orders 不存在：多租户迁移未跑，无法读订单")
    _, role = _actor(identity)
    money_ok = _money_visible(role)
    row = engine.conn.execute(
        f"SELECT {_ORDER_ROW_COLS} FROM mt_orders WHERE id=?",
        (order_id,)).fetchone()
    if row is None:
        raise ApiError(404, "ORDER_NOT_FOUND", f"订单不存在：{order_id}")
    out = _order_row(row, money_ok=money_ok)
    missing: list[str] = []
    related: dict[str, list] = {}
    for table, sql, args, key in (
        ("mt_order_transitions",
         "SELECT * FROM mt_order_transitions WHERE order_id=?"
         " ORDER BY created_at_ms, id", (order_id,), "transitions"),
        ("mt_payment_events",
         "SELECT * FROM mt_payment_events WHERE order_id=?"
         " ORDER BY received_at_ms, event_id", (order_id,), "payment_events"),
        ("mt_fulfillment_receipts",
         "SELECT * FROM mt_fulfillment_receipts WHERE order_id=?"
         " ORDER BY created_at_ms, id", (order_id,), "receipts"),
        ("mt_refunds",
         "SELECT * FROM mt_refunds WHERE order_id=?"
         " ORDER BY created_at_ms, id", (order_id,), "refunds"),
        ("mt_coupon_redemptions",
         "SELECT * FROM mt_coupon_redemptions WHERE order_id=?",
         (order_id,), "coupons"),
    ):
        if not _table_exists(engine.conn, table):
            missing.append(table)
            related[key] = []
        else:
            related[key] = [dict(r) for r in
                            engine.conn.execute(sql, args).fetchall()]
    if not money_ok:
        for r in related["refunds"]:
            r["amount_minor"] = None
    out.update(related)
    out["missing_tables"] = missing
    out["amount_hidden_for_role"] = not money_ok
    return out


# ---------------------------------------------------------------- 后台：功能开关
def _flags_with_state(connection: sqlite3.Connection) -> list[dict]:
    overrides: dict[str, dict] = {}
    if _table_exists(connection, "gv_flags"):
        for row in connection.execute(
                "SELECT key, enabled, updated_by, updated_at_ms"
                " FROM gv_flags").fetchall():
            overrides[row[0]] = {"enabled": bool(row[1]),
                                 "updated_by": row[2],
                                 "updated_at_ms": row[3]}
    out = []
    for flag in FLAG_REGISTRY:
        item = dict(flag)
        state = overrides.get(flag["key"])
        item["enabled"] = state["enabled"] if state else False
        item["updated_by"] = state["updated_by"] if state else None
        item["updated_at_ms"] = state["updated_at_ms"] if state else None
        item["live_push"] = False
        item["applies_at"] = "next deploy"
        out.append(item)
    return out


@router.get("/flags")
def list_flags(engine: GovernanceEngine = Depends(_engine_dep),
               identity: dict = Depends(require_roles(*AUDIT_READ_ROLES))):
    """功能开关（D-09）：三层开关登记表 + 部署期期望态。

    静态站无实时下发：enabled 是期望态，下次发版生效；默认全关。
    """
    return {"flags": _flags_with_state(engine.conn),
            "live_push": False,
            "note": "静态站没有服务端开关可实时下发；启用只改部署期期望态，不改变线上站"}


class FlagSetInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    enabled: bool


@router.post("/flags/{key}")
def set_flag(key: str, payload: FlagSetInput,
             engine: GovernanceEngine = Depends(_engine_dep),
             identity: dict = Depends(require_roles("owner", "operator"))):
    """改一个开关的期望态（D-09）：只记期望态 + 审计日志，不声称实时下发。"""
    if key not in _FLAG_KEYS:
        raise ApiError(404, "FLAG_NOT_FOUND", f"开关不存在：{key}")
    actor, role = _actor(identity)
    now = engine_mod.now_ms()
    before = next((f for f in _flags_with_state(engine.conn)
                   if f["key"] == key), None)
    engine.conn.execute(
        "INSERT INTO gv_flags (key, enabled, updated_by, updated_at_ms)"
        " VALUES (?, ?, ?, ?) ON CONFLICT(key) DO UPDATE SET"
        " enabled=excluded.enabled, updated_by=excluded.updated_by,"
        " updated_at_ms=excluded.updated_at_ms",
        (key, 1 if payload.enabled else 0, actor, now))
    engine._audit(actor=actor, actor_role=role, action="admin.flags.set",
                  object_type="flag", object_id=key,
                  before={"enabled": before["enabled"]} if before else {},
                  after={"enabled": payload.enabled})
    engine.conn.commit()
    out = next(f for f in _flags_with_state(engine.conn) if f["key"] == key)
    return {"flag": out}


# ---------------------------------------------------------------- 后台：公告发布
class AnnouncementInput(BaseModel):
    model_config = ConfigDict(str_strip_whitespace=True)
    title: str = Field(min_length=1, max_length=200)
    body: str = Field(default="", max_length=10000)
    channel: str = Field(default="site", min_length=1, max_length=40)
    publish_at_ms: int | None = None
    draft: bool = False


def _announcement_row(row: sqlite3.Row) -> dict:
    return {"id": row["id"], "title": row["title"], "body": row["body"],
            "channel": row["channel"], "status": row["status"],
            "author": row["author"],
            "scheduled_at_ms": row["scheduled_at_ms"],
            "published_at_ms": row["published_at_ms"],
            "retracted_at_ms": row["retracted_at_ms"],
            "created_at_ms": row["created_at_ms"],
            "updated_at_ms": row["updated_at_ms"]}


@router.get("/announcements")
def list_announcements(status: str | None = Query(default=None),
                       limit: int = Query(default=50, ge=1, le=100),
                       offset: int = Query(default=0, ge=0),
                       engine: GovernanceEngine = Depends(_engine_dep),
                       identity: dict = Depends(require_roles(*AUDIT_READ_ROLES))):
    """公告列表（D-09）：flags.html 与 announcements.html 两处同源。
    reviewer（只读角色）只看已发布列表，不可见草稿与定时待发。
    """
    if status is not None and status not in _ANNOUNCEMENT_STATUSES:
        raise ApiError(400, "BAD_STATUS",
                       f"status 只认 {', '.join(_ANNOUNCEMENT_STATUSES)}")
    _, role = _actor(identity)
    where = ["1=1"]
    args: list = []
    if role == "reviewer":
        where.append("status='published'")
    if status:
        if role == "reviewer" and status != "published":
            raise ApiError(403, "RBAC_FORBIDDEN", "只读角色只能看已发布公告")
        where.append("status=?")
        args.append(status)
    where_sql = " AND ".join(where)
    now = engine_mod.now_ms()
    total = engine.conn.execute(
        f"SELECT COUNT(*) FROM gv_announcements WHERE {where_sql}",
        args).fetchone()[0]
    rows = engine.conn.execute(
        f"SELECT * FROM gv_announcements WHERE {where_sql}"
        " ORDER BY created_at_ms DESC, id DESC LIMIT ? OFFSET ?",
        (*args, limit, offset)).fetchall()
    items = []
    for r in rows:
        item = _announcement_row(r)
        item["due"] = (item["status"] == "scheduled"
                       and item["scheduled_at_ms"] is not None
                       and item["scheduled_at_ms"] <= now)
        items.append(item)
    return {"announcements": items,
            "total": total, "limit": limit, "offset": offset,
            "delivery": "静态站上的公告仍靠改代码发版；本接口是公告事实来源，发版时取用"}


@router.post("/announcements")
def create_announcement(payload: AnnouncementInput,
                        engine: GovernanceEngine = Depends(_engine_dep),
                        identity: dict = Depends(require_roles("owner", "operator"))):
    """新建公告（D-09）：草稿 → 定时 / 立即发布 → 可撤回。

    draft=true 只存草稿；否则 publish_at_ms 为空或已到时间则立即发布，
    否则为定时待发；定时到了不会自动翻状态（无后台翻转任务），列表会标 due。
    """
    actor, role = _actor(identity)
    now = engine_mod.now_ms()
    if payload.draft:
        status = "draft"
        published_at: int | None = None
    elif payload.publish_at_ms is None or payload.publish_at_ms <= now:
        status = "published"
        published_at = now
    else:
        status = "scheduled"
        published_at = None
    ann_id = engine_mod._new_id("ann")
    engine.conn.execute(
        "INSERT INTO gv_announcements (id, title, body, channel, status,"
        " author, scheduled_at_ms, published_at_ms, retracted_at_ms,"
        " created_at_ms, updated_at_ms) VALUES (?, ?, ?, ?, ?, ?, ?, ?, NULL, ?, ?)",
        (ann_id, payload.title, payload.body, payload.channel, status, actor,
         payload.publish_at_ms, published_at, now, now))
    engine._audit(actor=actor, actor_role=role,
                  action="admin.announcements.create",
                  object_type="announcement", object_id=ann_id,
                  after={"title": payload.title, "status": status})
    engine.conn.commit()
    row = engine.conn.execute(
        "SELECT * FROM gv_announcements WHERE id=?", (ann_id,)).fetchone()
    return {"announcement": _announcement_row(row)}


@router.post("/announcements/{announcement_id}/retract")
def retract_announcement(announcement_id: str,
                         engine: GovernanceEngine = Depends(_engine_dep),
                         identity: dict = Depends(require_roles("owner", "operator"))):
    """撤回公告（D-09）：published / scheduled → retracted，记审计日志。"""
    actor, role = _actor(identity)
    row = engine.conn.execute(
        "SELECT * FROM gv_announcements WHERE id=?",
        (announcement_id,)).fetchone()
    if row is None:
        raise ApiError(404, "ANNOUNCEMENT_NOT_FOUND",
                       f"公告不存在：{announcement_id}")
    if row["status"] not in ("published", "scheduled"):
        raise ApiError(409, "INVALID_STATE",
                       f"公告当前状态 {row['status']}，只有 published / scheduled 可撤回")
    now = engine_mod.now_ms()
    engine.conn.execute(
        "UPDATE gv_announcements SET status='retracted', retracted_at_ms=?,"
        " updated_at_ms=? WHERE id=?", (now, now, announcement_id))
    engine._audit(actor=actor, actor_role=role,
                  action="admin.announcements.retract",
                  object_type="announcement", object_id=announcement_id,
                  before={"status": row["status"]},
                  after={"status": "retracted"})
    engine.conn.commit()
    return {"announcement": _announcement_row(engine.conn.execute(
        "SELECT * FROM gv_announcements WHERE id=?",
        (announcement_id,)).fetchone())}


# ---------------------------------------------------------------- 后台：后台设置
def _setting_get(connection: sqlite3.Connection, key: str):
    row = connection.execute(
        "SELECT value_json FROM gv_admin_settings WHERE key=?",
        (key,)).fetchone()
    if row is None:
        return None
    return json.loads(row[0])


def _setting_set(connection: sqlite3.Connection, key: str, value,
                 actor: str) -> None:
    connection.execute(
        "INSERT INTO gv_admin_settings (key, value_json, updated_by,"
        " updated_at_ms) VALUES (?, ?, ?, ?)"
        " ON CONFLICT(key) DO UPDATE SET"
        " value_json=excluded.value_json, updated_by=excluded.updated_by,"
        " updated_at_ms=excluded.updated_at_ms",
        (key, json.dumps(value, ensure_ascii=False), actor,
         engine_mod.now_ms()))


def _settings_validate(payload: dict) -> dict:
    """白名单校验：未知键 400；密钥类键名 400；类型不对 400。
    返回 {扁平键: 值}。"""
    if not isinstance(payload, dict):
        raise ApiError(400, "BAD_SETTINGS", "settings 请求体必须是对象")
    out: dict = {}
    for key, value in payload.items():
        lowered = key.lower()
        if any(s in lowered for s in _SECRET_LIKE):
            raise ApiError(400, "SECRET_KEY_REJECTED",
                           f"密钥类配置永不经此接口：{key}")
        if key not in _SETTINGS_WRITABLE:
            raise ApiError(400, "UNKNOWN_SETTING",
                           f"未知或不可写的配置项：{key}")
        if key == "payout.threshold_minor":
            if not isinstance(value, int) or isinstance(value, bool) \
                    or value < 0:
                raise ApiError(400, "BAD_SETTING_VALUE",
                               "payout.threshold_minor 必须是不小于 0 的整数（分）")
        else:  # merchant_id
            if not isinstance(value, str) or not (1 <= len(value) <= 64):
                raise ApiError(400, "BAD_SETTING_VALUE",
                               f"{key} 必须是 1–64 字符的字符串")
        out[key] = value
    if not out:
        raise ApiError(400, "BAD_SETTINGS", "未提供任何可写配置项")
    return out


@router.get("/settings")
def get_settings(engine: GovernanceEngine = Depends(_engine_dep),
                 identity: dict = Depends(require_roles("owner", "operator"))):
    """后台设置（D-09）：支付渠道、提现规则、结算规则、记账主体。

    商户号只报“是否已配置”，永不回显。域名、关停、所有权转让未实现，
    各自报 available: false + 原因，不冒充可操作。
    """
    conn = engine.conn
    wechat = _setting_get(conn, "payment_channels.wechat_pay.merchant_id")
    alipay = _setting_get(conn, "payment_channels.alipay.merchant_id")
    threshold = _setting_get(conn, "payout.threshold_minor")
    return {
        "payment_channels": {
            "wechat_pay": {"status": "not_connected",
                           "merchant_id_configured": wechat is not None},
            "alipay": {"status": "not_connected",
                       "merchant_id_configured": alipay is not None},
            "note": "商户号提交后只存后端配置，不回显；密钥、证书永不经此接口",
        },
        "payout": {
            "threshold_minor": threshold,
            "configured": threshold is not None,
            "suggestion_minor": 10000,
            "suggestion_source": "财务系统设计稿：提现门槛建议 100 元"
                                 "（未配置前仅为建议值，不执行）",
        },
        "settlement": {
            "cycle": "monthly",
            "payment_terms": "T+15",
            "summary_by_day": 5,
            "source": "财务系统设计稿：月度汇总（每月 5 日前出汇总单）、月结 + 账期 T+15",
        },
        "accounting": {
            "entity": "公司",
            "settlement_account": "公司对公账户",
            "source": "Noah 2026-11-30 已定",
        },
        "domain": {
            "configured": False,
            "value": None,
            "reason": "域名未在后端配置中登记；改域名是危险操作，需二次确认，本次未实现",
        },
        "dangerous_ops": {
            "transfer_ownership": {"available": False,
                                   "reason": "危险操作，需 Noah 单独确认，未实现"},
            "shutdown_site": {"available": False,
                              "reason": "危险操作，需 Noah 单独确认，未实现"},
            "change_domain": {"available": False,
                              "reason": "危险操作，需二次确认，未实现"},
        },
    }


@router.post("/settings")
def update_settings(payload: dict,
                    engine: GovernanceEngine = Depends(_engine_dep),
                    identity: dict = Depends(require_roles("owner", "operator"))):
    """保存后台设置（D-09）：只接受白名单内的非敏感配置，记审计日志。"""
    actor, role = _actor(identity)
    values = _settings_validate(payload)
    for key, value in values.items():
        _setting_set(engine.conn, key, value, actor)
    engine._audit(actor=actor, actor_role=role, action="admin.settings.set",
                  object_type="settings", object_id="settings",
                  after={k: ("<configured>" if "merchant_id" in k else v)
                         for k, v in values.items()})
    engine.conn.commit()
    return {"updated": sorted(values), "note": "商户号已保存，不回显"}


# ---------------------------------------------------------------- 后台：角色表
@router.get("/roles")
def list_roles(engine: GovernanceEngine = Depends(_engine_dep),
               identity: dict = Depends(require_roles("owner", "operator"))):
    """角色表（D-09）：服务端已实现的角色 + 设计稿里有、服务端尚无的角色。
    所有权转让未实现。
    """
    return {
        "roles": [
            {"id": "owner", "name": "所有者", "source": "server",
             "scope": "全部后台能力"},
            {"id": "operator", "name": "管理员", "source": "server",
             "scope": "除所有权转让与默认收款账户外全部"},
            {"id": "reviewer", "name": "审核员", "source": "server",
             "scope": "审核队列与审计日志只读；金额与邮箱不可见"},
        ],
        "not_implemented": [
            {"id": "finance", "name": "财务角色",
             "reason": "设计稿角色，服务端代码里尚不存在"},
            {"id": "read_only", "name": "只读角色",
             "reason": "设计稿角色，服务端代码里尚不存在"},
        ],
        "capabilities": {
            "transfer_ownership": {
                "available": False,
                "reason": "危险操作，需 Noah 单独确认，未实现",
            },
        },
    }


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
