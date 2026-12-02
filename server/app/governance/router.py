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
