"""D-06 / D-07 / D-08 —— pytest harness（垫片）。

跑法（仓库根目录，Python 3.12）：
    python -m pytest server/app/governance/tests/test_governance_d060708.py -q

覆盖：GET /api/v1/admin/users（列表 / 搜索 / 状态筛选 / 分页 /
mt_users 表缺失时 501）、GET /users/{id}（详情 + 关联计数 +
404）、GET /users/export（CSV + users.export 审计日志）、
GET /review/appeals（申诉队列 + 换人复核 403）、
POST /review/{kind}/{item_id}/l1/scan 与 GET .../l1
（通过进人工队列 / 密钥命中直接拒 / 草稿 409 / manifest 非法 JSON 422）。

垫片边界（诚实标注）：本文件只挂 governance 两个 router 的最小
FastAPI 应用（与 test_governance.py 同一做法，不调 create_app）；
``app.multitenant.api`` 在本机垫片里是 stub（只提供
``current_identity``，供 user_router 的依赖覆盖注入——与生产同一
依赖对象，行为一致）；真实全量 pytest（含真实 multitenant 导入链）
待 Windows / CI 跑。计费与余额口径本批一个未改。
"""

from __future__ import annotations

import sqlite3
import sys
import tempfile
import types
from pathlib import Path

import pytest
from fastapi import FastAPI
from fastapi.testclient import TestClient

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))

# 垫片：只 stub current_identity（user_router 的依赖）；其余导入走真实模块。
_stub_api = types.ModuleType("app.multitenant.api")


def _stub_current_identity(request=None):  # noqa: ARG001
    return {"user": {"id": "user-1", "status": "active"}}


_stub_api.current_identity = _stub_current_identity
sys.modules.setdefault("app.multitenant.api", _stub_api)

from app.errors import ApiError  # noqa: E402
from app.governance.router import router as gov_router  # noqa: E402
from app.governance.router import user_router as gov_user_router  # noqa: E402
from app.governance.router import _user_public_row  # noqa: E402
from app.governance import store  # noqa: E402
from app.multitenant.api import current_identity  # noqa: E402

ADMIN_TOKEN = "test-admin-token-please-rotate"


class SettingsStub:
    def __init__(self, db_path: str):
        self.database_url = f"sqlite:///{db_path}"
        self.admin_token = ADMIN_TOKEN
        self.admin_username = "owner"
        self.admin_email = ""
        self.admin_password_hash = ""
        self.privacy_salt = ""


MT_TABLES = """
CREATE TABLE IF NOT EXISTS mt_users (
    id TEXT PRIMARY KEY,
    email TEXT NOT NULL UNIQUE,
    password_hash TEXT NOT NULL,
    email_verified_at_ms BIGINT,
    status TEXT NOT NULL CHECK (status IN ('active','disabled')),
    display_name TEXT NOT NULL DEFAULT '',
    avatar TEXT NOT NULL DEFAULT '',
    created_at_ms BIGINT NOT NULL,
    updated_at_ms BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS mt_orgs (
    id TEXT PRIMARY KEY,
    name TEXT NOT NULL,
    status TEXT NOT NULL CHECK (status IN ('active','suspended')),
    created_at_ms BIGINT NOT NULL,
    updated_at_ms BIGINT NOT NULL
);
CREATE TABLE IF NOT EXISTS mt_memberships (
    org_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    role TEXT NOT NULL CHECK (role IN ('owner','admin','member')),
    created_at_ms BIGINT NOT NULL,
    PRIMARY KEY (org_id, user_id)
);
CREATE TABLE IF NOT EXISTS mt_orders (
    id TEXT PRIMARY KEY,
    org_id TEXT NOT NULL,
    user_id TEXT NOT NULL,
    created_at_ms BIGINT NOT NULL
);
"""


def _make_app(db_path: str, with_mt_tables: bool = True):
    app = FastAPI()

    @app.exception_handler(ApiError)
    async def api_error_handler(_request, exc: ApiError):
        from fastapi.responses import JSONResponse
        return JSONResponse(status_code=exc.status_code,
                            content={"ok": False, "code": exc.code,
                                     "error": exc.message})

    app.state.settings = SettingsStub(db_path)
    app.include_router(gov_router)
    app.include_router(gov_user_router)
    app.dependency_overrides[current_identity] = lambda: {
        "user": {"id": "user-1", "status": "active"}}
    if with_mt_tables:
        conn = sqlite3.connect(db_path)
        conn.executescript(MT_TABLES)
        conn.commit()
        conn.close()
    return app


@pytest.fixture()
def client(tmp_path):
    db_path = str(tmp_path / "gov.db")
    with TestClient(_make_app(db_path)) as c:
        yield c, db_path


@pytest.fixture()
def bare_client(tmp_path):
    """多租户迁移未跑的库：mt_users 表不存在。"""
    db_path = str(tmp_path / "gov-bare.db")
    with TestClient(_make_app(db_path, with_mt_tables=False)) as c:
        yield c


def auth_headers():
    return {"Authorization": f"Bearer {ADMIN_TOKEN}"}


def seed_user(db_path: str, user_id: str, email: str,
              status: str = "active", display_name: str = ""):
    conn = sqlite3.connect(db_path)
    conn.execute(
        "INSERT INTO mt_users (id, email, password_hash, status,"
        " display_name, avatar, created_at_ms, updated_at_ms)"
        " VALUES (?, ?, 'x', ?, ?, '', 1800000000000, 1800000000000)",
        (user_id, email, status, display_name))
    conn.commit()
    conn.close()


GOOD_MANIFEST = {
    "id": "test-skill", "name": "测试 Skill", "version": "1.0.0",
    "kind": "skill", "description": "一个测试用的 Skill。",
    "permissions": [{"scope": "read", "reason": "读取用户选择的目录"}],
}


def submit_skill(client, title="扫描 Skill", kind="skill", with_l1=True):
    """提交一个审核对象。with_l1=True 时提交即附 L1 核对（进待人工）；
    with_l1=False 时只提交（停在 submitted，可跑服务端 L1 扫描）。"""
    r = client.post("/api/v1/account/governance/review",
                    json={"kind": kind, "title": title})
    assert r.status_code == 200
    item_id = r.json()["item"]["id"]
    payload = None
    if with_l1:
        payload = {"checks": {"manifest_ok": True, "tests_passed": True,
                              "permission_list_ok": True,
                              "secret_scan_ok": True},
                   "evidence": "manifest 通过；pytest 12/12；权限清单有理由；"
                               "密钥扫描 0 命中"}
    r = client.post(
        f"/api/v1/account/governance/review/{kind}/{item_id}/submit",
        json=payload)
    assert r.status_code == 200
    return item_id


# ------------------------------------------------------------ D-06 用户列表
def test_users_list_empty_then_seeded(client):
    c, db_path = client
    r = c.get("/api/v1/admin/users", headers=auth_headers())
    assert r.status_code == 200
    assert r.json()["users"] == [] and r.json()["total"] == 0
    r = c.get("/api/v1/admin/users")
    assert r.status_code == 401
    seed_user(db_path, "u-1", "a@example.com", display_name="甲")
    seed_user(db_path, "u-2", "b@example.com", status="disabled",
              display_name="乙")
    r = c.get("/api/v1/admin/users", headers=auth_headers())
    assert r.status_code == 200
    body = r.json()
    assert body["total"] == 2
    by_id = {u["id"]: u for u in body["users"]}
    first = by_id["u-1"]
    assert first["email"] == "a@example.com"
    assert first["email_hidden"] is False
    assert first["trust_score"] == 50
    assert first["last_active_ms"] is None  # 无来源，不编造
    assert first["related_counts"] == {"orders": 0, "skills": 0, "demos": 0}
    # 搜索与状态筛选
    r = c.get("/api/v1/admin/users?q=b@example",
              headers=auth_headers())
    assert [u["id"] for u in r.json()["users"]] == ["u-2"]
    r = c.get("/api/v1/admin/users?status=disabled",
              headers=auth_headers())
    assert [u["id"] for u in r.json()["users"]] == ["u-2"]
    r = c.get("/api/v1/admin/users?status=muted",
              headers=auth_headers())
    assert r.status_code == 400  # 禁言是治理处置，不是账号 status


def test_users_list_501_without_mt_table(bare_client):
    r = bare_client.get("/api/v1/admin/users", headers=auth_headers())
    assert r.status_code == 501
    assert r.json()["code"] == "USERS_TABLE_NOT_READY"


def test_user_detail_and_404(client):
    c, db_path = client
    seed_user(db_path, "u-1", "a@example.com", display_name="甲")
    r = c.get("/api/v1/admin/users/u-1", headers=auth_headers())
    assert r.status_code == 200
    body = r.json()
    assert body["id"] == "u-1" and body["display_name"] == "甲"
    assert body["penalty_records"] == [] and body["active_strikes"] == []
    r = c.get("/api/v1/admin/users/no-such-user", headers=auth_headers())
    assert r.status_code == 404
    assert r.json()["code"] == "USER_NOT_FOUND"


def test_users_export_csv_and_audit(client):
    c, db_path = client
    seed_user(db_path, "u-1", "a@example.com", display_name="甲")
    r = c.get("/api/v1/admin/users/export", headers=auth_headers())
    assert r.status_code == 200
    assert "user_id,display_name,email,status" in r.text
    assert "a@example.com" in r.text
    r2 = c.get("/api/v1/admin/audit?action=users.export",
               headers=auth_headers())
    assert len(r2.json()["entries"]) == 1


def test_reviewer_email_hidden_unit():
    """审核角色看不到邮箱：直接测行映射函数（HTTP 层只有一个 owner
    token，无法模拟 reviewer 身份）。"""
    conn = sqlite3.connect(":memory:")
    conn.executescript(
        "CREATE TABLE gv_review_items (id TEXT PRIMARY KEY, kind TEXT,"
        " title TEXT, author_id TEXT, state TEXT, l1_result TEXT,"
        " trust_score INTEGER DEFAULT 50, version INTEGER DEFAULT 1,"
        " created_at_ms INTEGER, updated_at_ms INTEGER, decided_by TEXT,"
        " decided_at_ms INTEGER, reason TEXT, rule_id TEXT);")
    from app.governance.engine import GovernanceEngine
    eng = GovernanceEngine(conn)
    row = {"id": "u-9", "display_name": "某用户", "email": "x@example.com",
           "status": "active", "email_verified_at_ms": None,
           "created_at_ms": 1, "updated_at_ms": 1}
    out = _user_public_row(row, columns={"display_name"}, role="reviewer",
                           engine=eng)
    assert out["email"] is None and out["email_hidden"] is True
    out2 = _user_public_row(row, columns={"display_name"}, role="owner",
                            engine=eng)
    assert out2["email"] == "x@example.com"
    conn.close()


# ------------------------------------------------------------ D-07 申诉队列
def test_appeals_list_and_same_reviewer_403(client):
    c, _db_path = client
    r = c.get("/api/v1/admin/review/appeals", headers=auth_headers())
    assert r.status_code == 200 and r.json()["items"] == []
    r = c.get("/api/v1/admin/review/appeals")
    assert r.status_code == 401
    item_id = submit_skill(c, "待拒 Skill")
    r = c.post(f"/api/v1/admin/review/skill/{item_id}/reject",
               json={"reason": "文档缺失"}, headers=auth_headers())
    assert r.status_code == 200
    r = c.post(f"/api/v1/account/governance/review/skill/{item_id}/appeal",
               json={"reason": "已补文档，请复核"})
    assert r.status_code == 200
    appeal_id = r.json()["appeal"]["id"]
    r = c.get("/api/v1/admin/review/appeals", headers=auth_headers())
    assert r.status_code == 200
    items = r.json()["items"]
    assert len(items) == 1 and items[0]["id"] == appeal_id
    assert items[0]["status"] == "open"
    assert (items[0]["due_at_ms"] - items[0]["created_at_ms"]
            == 14 * 86_400_000)
    r = c.get("/api/v1/admin/review/appeals?status=upheld",
              headers=auth_headers())
    assert r.json()["items"] == []
    # 同一人复核 → 403 换人复核（HTTP 层 token 身份是 bearer，与首次
    # 处置人同一人；换人后的 uphold 路径由引擎单测覆盖）。
    r = c.post(f"/api/v1/admin/review/appeals/{appeal_id}/decide",
               json={"uphold": True, "note": "同意"},
               headers=auth_headers())
    assert r.status_code == 403
    assert r.json()["code"] == "APPEAL_SAME_REVIEWER"


# ------------------------------------------------------------ D-08 L1 扫描器
def test_l1_scan_pass_goes_to_human(client):
    c, _db_path = client
    item_id = submit_skill(c, "扫描 Skill", with_l1=False)
    r = c.post(f"/api/v1/admin/review/skill/{item_id}/l1/scan",
               json={"manifest": GOOD_MANIFEST, "content": "用法示例",
                     "test_report": "12 passed in 0.42s"},
               headers=auth_headers())
    assert r.status_code == 200
    assert r.json()["item"]["state"] == "pending_human"
    assert r.json()["scan"]["passed"] is True
    r = c.get(f"/api/v1/admin/review/skill/{item_id}/l1",
              headers=auth_headers())
    assert r.status_code == 200
    assert r.json()["item"]["l1_result"] == "pass"
    assert len(r.json()["scans"]) == 1
    assert r.json()["scans"][0]["passed"] is True
    assert r.json()["scans"][0]["checks"]["secret_scan_ok"] is True


def test_l1_scan_secret_auto_rejects(client):
    c, _db_path = client
    item_id = submit_skill(c, "带密钥的 Skill", with_l1=False)
    r = c.post(f"/api/v1/admin/review/skill/{item_id}/l1/scan",
               json={"manifest": GOOD_MANIFEST,
                     "content": "token = \"ghp_abcdefghij1234567890\"",
                     "test_report": "12 passed"},
               headers=auth_headers())
    assert r.status_code == 200
    assert r.json()["item"]["state"] == "auto_rejected"
    assert r.json()["scan"]["checks"]["secret_scan_ok"] is False
    assert "ghp_abcdefghij1234567890" not in r.text  # 命中原文不回显
    r = c.get("/api/v1/admin/review/skills?state=pending_human",
              headers=auth_headers())
    assert r.json()["items"] == []  # 失败直接拒，不进人工队列


def test_l1_scan_draft_409_and_bad_json_422(client):
    c, _db_path = client
    r = c.post("/api/v1/account/governance/review",
               json={"kind": "skill", "title": "草稿"})
    draft_id = r.json()["item"]["id"]
    r = c.post(f"/api/v1/admin/review/skill/{draft_id}/l1/scan",
               json={"manifest": GOOD_MANIFEST, "test_report": "1 passed"},
               headers=auth_headers())
    assert r.status_code == 409
    assert r.json()["code"] == "INVALID_STATE"
    item_id = submit_skill(c, "JSON 错的 Skill", with_l1=False)
    r = c.post(f"/api/v1/admin/review/skill/{item_id}/l1/scan",
               json={"manifest_text": "{not json",
                     "test_report": "1 passed"},
               headers=auth_headers())
    assert r.status_code == 422
    assert r.json()["code"] == "BAD_MANIFEST_JSON"


def test_l1_scan_demo_without_manifest(client):
    c, _db_path = client
    item_id = submit_skill(c, "干净 Demo", kind="demo", with_l1=False)
    r = c.post(f"/api/v1/admin/review/demo/{item_id}/l1/scan",
               json={"content": "作品介绍，无代码。"},
               headers=auth_headers())
    assert r.status_code == 200
    assert r.json()["item"]["state"] == "pending_human"
    assert r.json()["scan"]["passed"] is True
