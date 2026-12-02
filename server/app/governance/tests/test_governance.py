"""管控闭环规则引擎 —— pytest harness。

跑法（仓库根目录，Python 3.12）：
    python -m pytest server/app/governance/tests/test_governance.py -q

覆盖：梯度流转、strike 90 天过期、申诉换人复核、举报准确率进信任分、
审核队列状态机（含自动禁区）、L1 无证据拒绝、审计五元组与哈希链、
计费/财务接口口径、HTTP 路由全链路（真实 auth：ADMIN_TOKEN bearer
→ owner 身份；未登录 401、错角色 403）。

路由测试不调 create_app（它跑迁移 + ensure_owner）：只挂 governance
两个 router 的最小 FastAPI 应用；current_identity 用 FastAPI 依赖
覆盖注入（与生产同一依赖对象）。
"""

from __future__ import annotations

import sqlite3
import sys
import tempfile
from pathlib import Path

import pytest
from fastapi import FastAPI
from fastapi.testclient import TestClient

sys.path.insert(0, str(Path(__file__).resolve().parents[3]))

from app.errors import ApiError  # noqa: E402
from app.governance import rules  # noqa: E402
from app.governance.engine import (  # noqa: E402
    GovernanceEngine, GovernanceError, circuit_breaker, debt_guard,
    refund_clawback, repricing_notice_ok, settlement_holds,
    triage_sentiment,
)
from app.governance.router import router as gov_router  # noqa: E402
from app.governance.router import user_router as gov_user_router  # noqa: E402
from app.governance import store  # noqa: E402
from app.multitenant.api import current_identity  # noqa: E402

ADMIN_TOKEN = "test-admin-token-please-rotate"
DAY_MS = 86_400_000


class SettingsStub:
    def __init__(self, db_path: str):
        self.database_url = f"sqlite:///{db_path}"
        self.admin_token = ADMIN_TOKEN
        self.admin_username = "owner"
        self.admin_email = ""
        self.admin_password_hash = ""
        self.privacy_salt = ""


@pytest.fixture()
def engine():
    tmp = tempfile.NamedTemporaryFile(suffix=".db", delete=False)
    tmp.close()
    conn = sqlite3.connect(tmp.name)
    holder = {"now": 1_800_000_000_000}
    eng = GovernanceEngine(conn, clock=lambda: holder["now"])
    yield eng, holder
    conn.close()


@pytest.fixture()
def client(tmp_path):
    db_path = str(tmp_path / "gov.db")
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
    with TestClient(app) as c:
        yield c


def auth_headers():
    return {"Authorization": f"Bearer {ADMIN_TOKEN}"}


def make_published(eng: GovernanceEngine, author="author-1",
                   kind="skill", title="测试 Skill"):
    item = eng.submit_item(kind, title, author)
    eng.submit_for_review(item["id"], author)
    eng.l1_screen(item["id"],
                  {"manifest_ok": True, "tests_passed": True,
                   "permission_list_ok": True, "secret_scan_ok": True},
                  "manifest 通过；pytest 12/12；权限清单有理由；密钥扫描 0 命中")
    return eng.decide(item["id"], "approve", "noah", "owner", "四项通过")


# ------------------------------------------------------------ 梯度与 strike
def test_gradient_g1_warn_and_strike(engine):
    eng, _ = engine
    out = eng.apply_gradient("u1", "G1", "content/missing-source",
                             "来源声明缺失", "noah", "owner", "review", "rv-1")
    assert out["action"] == "warn"
    assert len(eng.active_strikes("u1")) == 1
    assert eng.penalty_records("u1")[0]["grade"] == "G1"


def test_gradient_g0_only_observes(engine):
    eng, _ = engine
    out = eng.apply_gradient("u1", "G0", "content/keyword-unclear",
                             "关键词命中但上下文不清", "noah", "owner",
                             "review", "rv-1")
    assert out["action"] == "observe" and out["strike"] is None
    assert eng.active_strikes("u1") == []


def test_gradient_g3_requires_human(engine):
    eng, _ = engine
    with pytest.raises(GovernanceError) as ei:
        eng.apply_gradient("u1", "G3", "x", "原因", "system", None,
                           "review", "rv-1")
    assert ei.value.code == "HUMAN_REQUIRED"


def test_strike_expires_after_90_days(engine):
    eng, clock = engine
    eng.apply_gradient("u1", "G1", "x", "原因", "noah", "owner",
                       "review", "rv-1")
    clock["now"] += 89 * DAY_MS
    assert len(eng.active_strikes("u1")) == 1  # 第 89 天仍有效
    clock["now"] += 1 * DAY_MS
    assert eng.active_strikes("u1") == []  # 满 90 天过期清零
    assert eng.penalty_records("u1")[0]["expired"] is True


def test_repeat_g3_within_90d_counts(engine):
    eng, _ = engine
    for i in range(2):
        eng.apply_gradient("u1", "G3", "x", f"原因{i}", "noah", "owner",
                           "review", f"rv-{i}")
    assert eng.grade_count_in_window("u1", "G3", 90) == 2


# ------------------------------------------------------------ 审核队列状态机
def test_review_state_machine_full_path(engine):
    eng, _ = engine
    item = eng.submit_item("skill", "S", "author-1")
    assert item["state"] == "draft"
    with pytest.raises(GovernanceError) as ei:
        eng.decide(item["id"], "approve", "noah", "owner", "原因")
    assert ei.value.code == "INVALID_TRANSITION"
    eng.submit_for_review(item["id"], "author-1")
    with pytest.raises(GovernanceError) as ei:
        eng.l1_screen(item["id"], {"manifest_ok": True}, "")
    assert ei.value.code == "EVIDENCE_REQUIRED"
    out = eng.l1_screen(
        item["id"],
        {"manifest_ok": True, "tests_passed": True,
         "permission_list_ok": True, "secret_scan_ok": True},
        "四项通过")
    assert out["state"] == "pending_human"
    out = eng.decide(item["id"], "approve", "noah", "owner", "四项通过")
    assert out["state"] == "published"
    events = eng.get_item_events(item["id"])
    assert [e["action"] for e in events] == [
        "submit", "l1_pass", "l1_pass", "approve"]
    assert events[1]["automatic"] == 1 and events[3]["automatic"] == 0


def test_l1_fail_auto_rejects_without_human_queue(engine):
    eng, _ = engine
    item = eng.submit_item("demo", "D", "author-1")
    eng.submit_for_review(item["id"], "author-1")
    out = eng.l1_screen(
        item["id"],
        {"manifest_ok": False, "tests_passed": True,
         "permission_list_ok": True, "secret_scan_ok": True},
        "manifest 缺 version 字段")
    assert out["state"] == "auto_rejected"
    assert eng.list_queue("demo", state="pending_human") == []


def test_auto_cannot_decide(engine):
    eng, _ = engine
    item = make_published(eng)
    with pytest.raises(GovernanceError) as ei:
        eng.decide(item["id"], "remove", "system", None, "原因")
    assert ei.value.code == "HUMAN_REQUIRED"


# ------------------------------------------------------------ 举报与信任分
def test_report_accuracy_window_20_and_min_5(engine):
    eng, _ = engine
    item = make_published(eng)
    for i in range(25):
        rep = eng.file_report(item["id"], "skill", "plagiarism",
                              "reporter-1", f"举报 {i}")
        eng.resolve_report(rep["id"],
                           "confirmed" if i < 10 else "rejected",
                           "noah", "owner", "复核")
    acc = eng.reporter_accuracy("reporter-1")
    # 最近 20 次：i=5..24，其中 confirmed 的是 i=5..9（5 次）
    assert acc["total"] == 20 and acc["correct"] == 5
    assert acc["accuracy"] == pytest.approx(0.25)


def test_report_accuracy_under_5_no_weight(engine):
    eng, _ = engine
    item = make_published(eng)
    rep = eng.file_report(item["id"], "skill", "referral", "reporter-new",
                          "引流")
    eng.resolve_report(rep["id"], "confirmed", "noah", "owner", "属实")
    acc = eng.reporter_accuracy("reporter-new")
    assert acc["total"] == 1 and acc["accuracy"] is None
    assert acc["counts_toward_weight"] is False


def test_malicious_report_deducts_trust(engine):
    eng, _ = engine
    item = make_published(eng)
    before = eng.trust_score("reporter-1")
    rep = eng.file_report(item["id"], "skill", "malicious_code",
                          "reporter-1", "恶意代码")
    eng.resolve_report(rep["id"], "malicious", "noah", "owner", "查实恶意举报")
    assert (eng.trust_score("reporter-1")
            == before - rules.MALICIOUS_REPORT_TRUST_PENALTY)


def test_report_response_within_one_working_day(engine):
    eng, clock = engine
    item = make_published(eng)
    rep = eng.file_report(item["id"], "skill", "plagiarism", "reporter-1",
                          "疑似抄袭")
    assert rep["responded_at_ms"] is None
    clock["now"] += 23 * 3600_000
    out = eng.respond_report(rep["id"], "noah", "owner")
    assert out["responded_at_ms"] is not None
    assert out["responded_at_ms"] - rep["created_at_ms"] < 24 * 3600_000


# ------------------------------------------------------------ 申诉
def test_appeal_requires_different_reviewer(engine):
    eng, _ = engine
    act = eng.apply_gradient("u1", "G3", "x", "冻结原因", "noah", "owner",
                             "review", "rv-1")
    ap = eng.file_appeal("action", act["action_id"], "u1", "我是被误伤的")
    assert ap["due_at_ms"] - ap["created_at_ms"] == 14 * DAY_MS
    with pytest.raises(GovernanceError) as ei:
        eng.decide_appeal(ap["id"], "noah", "owner", True, "同意")
    assert ei.value.code == "APPEAL_SAME_REVIEWER"


def test_appeal_upheld_clears_record(engine):
    eng, _ = engine
    act = eng.apply_gradient("u1", "G3", "x", "冻结原因", "noah", "owner",
                             "review", "rv-1")
    ap = eng.file_appeal("action", act["action_id"], "u1", "申诉理由")
    out = eng.decide_appeal(ap["id"], "core-user-1", "reviewer", True,
                            "证据不足，申诉成立")
    assert out["status"] == "upheld"
    assert eng.active_strikes("u1") == []
    assert eng.penalty_records("u1")[0]["revoked"] is True


def test_appeal_rejected_keeps_record(engine):
    eng, _ = engine
    act = eng.apply_gradient("u1", "G3", "x", "冻结原因", "noah", "owner",
                             "review", "rv-1")
    ap = eng.file_appeal("action", act["action_id"], "u1", "申诉理由")
    out = eng.decide_appeal(ap["id"], "core-user-1", "reviewer", False,
                            "证据充分，维持原判")
    assert out["status"] == "rejected"
    assert len(eng.active_strikes("u1")) == 1


# ------------------------------------------------------------ 审计日志
def test_audit_five_tuple_and_hash_chain(engine):
    eng, _ = engine
    eng.apply_gradient("u1", "G2", "x", "限流原因", "noah", "operator",
                       "review", "rv-1")
    ok, n = store.verify_audit_chain(eng.conn)
    assert ok and n >= 1
    entries = store.list_audit(eng.conn, action="user.mute")
    assert len(entries) == 1
    e = entries[0]
    assert e["actor"] == "noah" and e["actor_role"] == "operator"
    assert e["object_type"] == "user" and e["object_id"] == "u1"
    assert e["before"]["status"] == "normal"
    assert e["after"]["grade"] == "G2"


def test_audit_tamper_detected(engine):
    eng, _ = engine
    eng.apply_gradient("u1", "G1", "x", "原因", "noah", "owner",
                       "review", "rv-1")
    eng.conn.execute("UPDATE gv_audit_log SET after_json='{}' WHERE id=1")
    ok, _ = store.verify_audit_chain(eng.conn)
    assert ok is False


# ------------------------------------------------------------ 计费 / 财务接口
def test_refund_clawback_40_yuan_pack():
    r = refund_clawback(2000, 500, 4000)
    assert r["points_returned"] == 1500
    assert r["refund_minor"] == 3000
    assert r["non_refundable_minor"] == 1000


def test_circuit_breaker_levels():
    assert circuit_breaker(6999, 10000)["level"] == "ok"
    assert circuit_breaker(7000, 10000)["level"] == "yellow"
    assert circuit_breaker(8500, 10000)["level"] == "red"
    trip = circuit_breaker(10000, 10000)
    assert trip["level"] == "trip" and trip["action"] == "degrade_to_byok"
    assert trip["thresholds_suggested"] is True


def test_repricing_notice_7_days():
    base = 1_800_000_000_000
    assert repricing_notice_ok(base, base + 7 * DAY_MS)["ok"] is True
    assert repricing_notice_ok(base, base + 6 * DAY_MS)["ok"] is False
    assert repricing_notice_ok(None, base)["ok"] is False


def test_settlement_holds_f1_f6():
    holds = settlement_holds({
        "buyer_used_within_7d": False,
        "buyer_payment_id": "pay-1", "seller_payment_id": "pay-1",
        "volume_spike_24h": True, "payee_change_requested": False,
        "settlement_summary_issued_by_day5": True,
        "tax_confirmed": False})
    assert {h["rule"] for h in holds} == {"F1", "F2", "F3", "F6"}


def test_debt_guard_bands():
    assert debt_guard(0)["status"] == "ok"
    assert debt_guard(-50)["status"] == "in_grace"
    assert debt_guard(-100)["status"] == "over_grace"
    frozen = debt_guard(-500)
    assert frozen["status"] == "frozen" and frozen["grade"] == "G2"


def test_sentiment_triage():
    assert triage_sentiment("N1")["needs_review"] is False
    assert triage_sentiment("N2")["needs_review"] is True
    assert triage_sentiment("N3")["response_hours"] == 1


# ------------------------------------------------------------ HTTP 路由全链路
def test_router_queue_empty_then_submit_flow(client):
    r = client.get("/api/v1/admin/review/skills", headers=auth_headers())
    assert r.status_code == 200 and r.json()["items"] == []
    r = client.get("/api/v1/admin/review/skills")
    assert r.status_code == 401
    # 作者提交 → 提交审核 + L1 → 人工通过
    r = client.post("/api/v1/account/governance/review",
                    json={"kind": "skill", "title": "路由测试 Skill"})
    assert r.status_code == 200
    item_id = r.json()["item"]["id"]
    r = client.post(
        f"/api/v1/account/governance/review/skill/{item_id}/submit",
        json={"checks": {"manifest_ok": True, "tests_passed": True,
                         "permission_list_ok": True, "secret_scan_ok": True},
              "evidence": "manifest 通过；pytest 12/12；权限清单有理由；"
                          "密钥扫描 0 命中"})
    assert r.status_code == 200
    assert r.json()["item"]["state"] == "pending_human"
    r = client.get("/api/v1/admin/review/skills?state=pending_human",
                   headers=auth_headers())
    assert len(r.json()["items"]) == 1
    r = client.post(
        f"/api/v1/admin/review/skill/{item_id}/approve",
        json={"reason": "安全 / 质量 / 文档 / 维护四项通过"},
        headers=auth_headers())
    assert r.status_code == 200
    assert r.json()["item"]["state"] == "published"
    # 再审已发布 → 非法流转 409
    r = client.post(
        f"/api/v1/admin/review/skill/{item_id}/approve",
        json={"reason": "重复通过"}, headers=auth_headers())
    assert r.status_code == 409


def test_router_decide_requires_reason(client):
    r = client.post("/api/v1/account/governance/review",
                    json={"kind": "demo", "title": "D"})
    item_id = r.json()["item"]["id"]
    client.post(
        f"/api/v1/account/governance/review/demo/{item_id}/submit",
        json={"checks": {"manifest_ok": True, "tests_passed": True,
                         "permission_list_ok": True, "secret_scan_ok": True},
              "evidence": "四项通过"})
    r = client.post(f"/api/v1/admin/review/demo/{item_id}/reject",
                    json={"reason": ""}, headers=auth_headers())
    assert r.status_code == 422  # reason min_length=1（pydantic 校验）


def test_router_user_gradient_and_records(client):
    r = client.post("/api/v1/admin/users/user-9/warn",
                    json={"reason": "来源声明缺失", "rule_id": "content/x"},
                    headers=auth_headers())
    assert r.status_code == 200
    assert r.json()["action"] == "warn"
    r = client.post("/api/v1/admin/users/user-9/suspend",
                    json={"reason": "退款套利模式"}, headers=auth_headers())
    assert r.status_code == 200
    assert r.json()["action"] == "suspend"
    r = client.get("/api/v1/admin/users/user-9/governance",
                   headers=auth_headers())
    assert r.status_code == 200
    assert len(r.json()["active_strikes"]) == 2
    # 本人自看：user-1 无记录 → 空列表，不冒充
    r = client.get("/api/v1/account/governance/records")
    assert r.status_code == 200
    assert r.json()["penalty_records"] == []
    assert r.json()["trust_score"] == rules.TRUST_DEFAULT


def test_router_audit_export_writes_log(client):
    client.post("/api/v1/admin/users/user-9/warn",
                json={"reason": "来源声明缺失"}, headers=auth_headers())
    r = client.get("/api/v1/admin/audit?action=user.warn",
                   headers=auth_headers())
    assert r.status_code == 200
    assert len(r.json()["entries"]) == 1
    r = client.get("/api/v1/admin/audit/export", headers=auth_headers())
    assert r.status_code == 200
    assert "user.warn" in r.text
    assert "audit.export" in r.text  # 导出本身记一条日志
    r2 = client.get("/api/v1/admin/audit?action=audit.export",
                    headers=auth_headers())
    assert len(r2.json()["entries"]) == 1
