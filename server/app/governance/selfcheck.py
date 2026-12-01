#!/usr/bin/env python3
"""管控闭环规则引擎自检（纯标准库，``python3 selfcheck.py`` 可跑）。

覆盖：梯度流转与跳级、strike 90 天过期、申诉换人复核与 14 天时限、
举报准确率进信任分（最近 20 次 / 少于 5 次不计权重）、审核队列
状态机（含自动禁区：自动不能终审）、L1 无证据拒绝、审计五元组与
哈希链（含篡改检测）、计费/财务接口口径（退款扣回、熔断三档、
重定价 7 天公告、F1–F6、负余额保护）、舆情 N1/N2/N3 联动。
不发任何网络请求、不读真实密钥、不碰计费与账本代码。
任一检查失败即退出码非零并打印失败项。
"""

from __future__ import annotations

import os
import sqlite3
import sys
import tempfile

sys.path.insert(0, os.path.dirname(os.path.dirname(os.path.abspath(__file__))))

import governance  # noqa: F401,E402
from governance import rules  # noqa: E402
from governance.engine import (  # noqa: E402
    GovernanceEngine, GovernanceError, circuit_breaker, debt_guard,
    refund_clawback, repricing_notice_ok, settlement_holds,
    triage_sentiment,
)
from governance import l1scan  # noqa: E402
from governance import store  # noqa: E402

FAILURES: list[str] = []
PASSES: list[str] = []


def check(name: str, cond: bool, detail: str = "") -> None:
    if cond:
        PASSES.append(name)
        print(f"  PASS {name}")
    else:
        FAILURES.append(name)
        print(f"  FAIL {name} {detail}")


def expect_error(name: str, code: str, fn, *args, **kwargs) -> None:
    try:
        fn(*args, **kwargs)
    except GovernanceError as exc:
        check(name, exc.code == code, f"got {exc.code}, want {code}")
        return
    check(name, False, "未抛错")


def fresh_engine(clock_ms: int = 1_800_000_000_000):
    tmp = tempfile.NamedTemporaryFile(suffix=".db", delete=False)
    tmp.close()
    conn = sqlite3.connect(tmp.name)
    holder = {"now": clock_ms}
    eng = GovernanceEngine(conn, clock=lambda: holder["now"])
    return eng, holder, tmp.name


def main() -> int:
    print("== 1. 导入与规则表 ==")
    check("rules-version", governance.RULEBOOK_VERSION == "2026-11-30.1")
    check("grades-5", rules.GRADE_ORDER == ("G0", "G1", "G2", "G3", "G4"))
    check("report-categories-4", len(rules.REPORT_CATEGORIES) == 4)
    check("review-states", len(rules.REVIEW_STATES) == 11)
    check("l1-checks-4", len(rules.L1_CHECKS) == 4)

    print("== 2. 审核队列状态机 ==")
    eng, clock, _path = fresh_engine()
    item = eng.submit_item("skill", "测试 Skill", "author-1")
    check("submit-draft", item["state"] == "draft")
    expect_error("approve-from-draft", "INVALID_TRANSITION",
                 eng.decide, item["id"], "approve", "noah", "owner", "原因")
    out = eng.submit_for_review(item["id"], "author-1")
    check("submit-submitted", out["state"] == "submitted")
    expect_error("l1-no-evidence", "EVIDENCE_REQUIRED",
                 eng.l1_screen, item["id"],
                 {"manifest_ok": True, "tests_passed": True,
                  "permission_list_ok": True, "secret_scan_ok": True}, "")
    out = eng.l1_screen(item["id"],
                        {"manifest_ok": True, "tests_passed": True,
                         "permission_list_ok": True, "secret_scan_ok": True},
                        "manifest 校验通过；pytest 12/12；权限清单 3 项均有理由；"
                        "密钥扫描 0 命中")
    check("l1-pass-pending-human", out["state"] == "pending_human")
    expect_error("auto-approve-forbidden", "HUMAN_REQUIRED",
                 eng.decide, item["id"], "approve", "system", None, "原因")
    out = eng.decide(item["id"], "approve", "noah", "owner",
                     "安全 / 质量 / 文档 / 维护四项通过", "content/l2-verified")
    check("approve-published", out["state"] == "published")
    # L1 失败直接拒，不进人工队列
    item2 = eng.submit_item("demo", "坏 Demo", "author-2")
    eng.submit_for_review(item2["id"], "author-2")
    out2 = eng.l1_screen(item2["id"],
                         {"manifest_ok": False, "tests_passed": True,
                          "permission_list_ok": True, "secret_scan_ok": True},
                         "manifest 校验失败：缺 version 字段")
    check("l1-fail-auto-rejected", out2["state"] == "auto_rejected")
    expect_error("rejected-no-appeal-path", "INVALID_TRANSITION",
                 eng.decide, item2["id"], "approve", "noah", "owner", "原因")

    print("== 3. 梯度流转与跳级 ==")
    eng2, clock2, _ = fresh_engine()
    out = eng2.apply_gradient("user-bad", "G1", "content/missing-source",
                              "来源声明缺失", "noah", "owner",
                              "review", "rv-x")
    check("g1-warn-strike", out["action"] == "warn"
          and len(eng2.active_strikes("user-bad")) == 1)
    expect_error("g3-auto-forbidden", "HUMAN_REQUIRED",
                 eng2.apply_gradient, "user-bad", "G3", "x", "原因",
                 "system", None, "review", "rv-x")
    out = eng2.apply_gradient("user-bad", "G3", "payment/refund-arbitrage",
                              "退款套利模式", "noah", "owner",
                              "review", "rv-y")
    check("g3-suspend", out["action"] == "suspend")
    check("g3-count-90d", eng2.grade_count_in_window("user-bad", "G3", 90) == 1)
    # 严重违规跳级表
    grade, _why = rules.SEVERE_SKIP["malicious_code_confirmed"]
    check("severe-skip-g4", grade == "G4")

    print("== 4. strike 90 天过期 ==")
    strikes = eng2.active_strikes("user-bad")
    check("strikes-before-expiry", len(strikes) == 2)
    clock2["now"] += 91 * 86_400_000
    check("strikes-expired-91d",
          len(eng2.active_strikes("user-bad")) == 0)
    g1_records = [r for r in eng2.penalty_records("user-bad")
                  if r["grade"] == "G1"]
    check("penalty-records-show-expired",
          len(g1_records) == 1 and g1_records[0]["expired"] is True)

    print("== 5. 举报准确率进信任分 ==")
    eng3, _c3, _ = fresh_engine()
    it = eng3.submit_item("skill", "被举报 Skill", "author-9")
    eng3.submit_for_review(it["id"], "author-9")
    eng3.l1_screen(it["id"], {"manifest_ok": True, "tests_passed": True,
                              "permission_list_ok": True,
                              "secret_scan_ok": True}, "四项通过")
    eng3.decide(it["id"], "approve", "noah", "owner", "四项通过")
    for i in range(6):
        rep = eng3.file_report(it["id"], "skill", "plagiarism",
                               "reporter-1", f"疑似抄袭 {i}")
        verdict = "confirmed" if i < 4 else "rejected"
        eng3.resolve_report(rep["id"], verdict, "noah", "owner", "复核结论")
    acc = eng3.reporter_accuracy("reporter-1")
    check("accuracy-4-of-6",
          acc["total"] == 6 and acc["correct"] == 4
          and abs(acc["accuracy"] - 4 / 6) < 1e-9
          and acc["counts_toward_weight"] is True)
    # 少于 5 次不扣权重、只记录
    rep = eng3.file_report(it["id"], "skill", "referral", "reporter-new", "引流")
    eng3.resolve_report(rep["id"], "confirmed", "noah", "owner", "属实")
    acc2 = eng3.reporter_accuracy("reporter-new")
    check("accuracy-under-5-no-weight",
          acc2["total"] == 1 and acc2["accuracy"] is None
          and acc2["counts_toward_weight"] is False)
    # 查实恶意举报扣信任分
    before = eng3.trust_score("reporter-1")
    rep2 = eng3.file_report(it["id"], "skill", "malicious_code",
                            "reporter-1", "恶意代码")
    eng3.resolve_report(rep2["id"], "malicious", "noah", "owner", "查实恶意举报")
    check("malicious-report-trust-penalty",
          eng3.trust_score("reporter-1")
          == before - rules.MALICIOUS_REPORT_TRUST_PENALTY)

    print("== 6. 申诉换人复核 + 14 天时限 ==")
    eng4, clock4, _ = fresh_engine()
    act = eng4.apply_gradient("user-x", "G3", "community/device-10",
                              "同一设备 10 账号互刷确认", "noah", "owner",
                              "review", "rv-z")
    ap = eng4.file_appeal("action", act["action_id"], "user-x", "我是被误伤的")
    check("appeal-due-14d",
          ap["due_at_ms"] - ap["created_at_ms"] == 14 * 86_400_000)
    expect_error("appeal-same-reviewer", "APPEAL_SAME_REVIEWER",
                 eng4.decide_appeal, ap["id"], "noah", "owner", True, "同意")
    out = eng4.decide_appeal(ap["id"], "core-user-1", "reviewer", True,
                             "复核：设备关联证据不足，申诉成立")
    check("appeal-upheld", out["status"] == "upheld")
    check("appeal-upheld-clears-record",
          len(eng4.active_strikes("user-x")) == 0
          and eng4.penalty_records("user-x")[0]["revoked"] is True)

    print("== 7. 审计五元组与哈希链 ==")
    ok, n = store.verify_audit_chain(eng4.conn)
    check("audit-chain-ok", ok and n > 0, f"n={n}")
    entries = store.list_audit(eng4.conn, action="user.suspend")
    check("audit-filter-action",
          len(entries) == 1 and entries[0]["actor"] == "noah"
          and entries[0]["after"]["grade"] == "G3")
    # 篡改检测：改一条即断链
    eng4.conn.execute(
        "UPDATE gv_audit_log SET after_json='{}' WHERE id=1")
    ok2, _ = store.verify_audit_chain(eng4.conn)
    check("audit-tamper-detected", ok2 is False)

    print("== 8. 计费 / 财务接口口径 ==")
    r = refund_clawback(2000, 500, 4000)
    check("refund-clawback-40yuan",
          r["points_returned"] == 1500 and r["refund_minor"] == 3000
          and r["non_refundable_minor"] == 1000, str(r))
    expect_error("refund-over-consumed", "BAD_AMOUNT",
                 refund_clawback, 100, 200, 4000)
    cb = circuit_breaker(7000, 10000)
    check("circuit-yellow-70", cb["level"] == "yellow")
    cb = circuit_breaker(8500, 10000)
    check("circuit-red-85", cb["level"] == "red"
          and cb["action"] == "limit_new_tasks")
    cb = circuit_breaker(10000, 10000)
    check("circuit-trip-100-byok", cb["level"] == "trip"
          and cb["action"] == "degrade_to_byok")
    cb = circuit_breaker(0, 0)
    check("circuit-zero-zero-ok", cb["level"] == "ok")
    ok7 = repricing_notice_ok(1_800_000_000_000,
                              1_800_000_000_000 + 7 * 86_400_000)
    check("repricing-7d-ok", ok7["ok"] is True)
    ok7b = repricing_notice_ok(None, 1_800_000_000_000)
    check("repricing-no-notice-g3",
          ok7b["ok"] is False and "G3" in ok7b["reason"])
    holds = settlement_holds({
        "buyer_used_within_7d": False,
        "buyer_payment_id": "pay-1", "seller_payment_id": "pay-1",
        "volume_spike_24h": True, "payee_change_requested": False,
        "settlement_summary_issued_by_day5": True,
        "tax_confirmed": False})
    got = {h["rule"] for h in holds}
    check("settlement-f1-f2-f3-f6", got == {"F1", "F2", "F3", "F6"}, str(got))
    check("debt-grace--50", debt_guard(-50)["status"] == "in_grace")
    check("debt-over-grace", debt_guard(-100)["status"] == "over_grace")
    check("debt-frozen-500", debt_guard(-500)["status"] == "frozen"
          and debt_guard(-500)["grade"] == "G2")

    print("== 9. 舆情联动 ==")
    check("sentiment-n1-no-review",
          triage_sentiment("N1")["needs_review"] is False)
    check("sentiment-n2-review",
          triage_sentiment("N2")["needs_review"] is True)
    check("sentiment-n3-1h",
          triage_sentiment("N3")["response_hours"] == 1)

    print("== 10. 公开处置日志（代号非真名） ==")
    eng5, _c5, _ = fresh_engine()
    eng5.apply_gradient("user-pub", "G3", "x", "冻结原因", "noah", "owner",
                        "review", "rv-p")
    pub = eng5.list_public_dispositions()
    check("public-log-one",
          len(pub) == 1 and pub[0]["grade"] == "G3"
          and "noah" not in pub[0]["actor_code"]
          and pub[0]["actor_code"].startswith("owner-"), str(pub))

    print("== 11. L1 自动扫描器（D-08）+ 申诉队列（D-07） ==")
    eng6, _c6, _ = fresh_engine()
    good_manifest = {
        "id": "test-skill", "name": "测试 Skill", "version": "1.0.0",
        "kind": "skill", "description": "一个测试用的 Skill。",
        "permissions": [{"scope": "read", "reason": "读取用户选择的目录"}],
    }
    scan = l1scan.scan_submission(
        kind="skill", manifest=good_manifest,
        content="示例用法：marguerite run test-skill",
        test_report="12 passed in 0.42s")
    check("l1scan-good-pass", scan["passed"] is True
          and all(scan["checks"].values()), str(scan["details"]))
    bad_manifest = dict(good_manifest)
    bad_manifest["version"] = "1.0"
    scan2 = l1scan.scan_submission(
        kind="skill", manifest=bad_manifest, content="",
        test_report="12 passed")
    check("l1scan-bad-version-fail", scan2["passed"] is False
          and scan2["checks"]["manifest_ok"] is False)
    scan3 = l1scan.scan_submission(
        kind="skill", manifest=good_manifest,
        content="api_key = \"sk-proj-abcdefghij1234567890\"",
        test_report="12 passed")
    check("l1scan-secret-fail", scan3["passed"] is False
          and scan3["checks"]["secret_scan_ok"] is False
          and "sk-proj-abcdefghij1234567890" not in str(scan3),
          "命中原文不得进输出")
    scan4 = l1scan.scan_submission(
        kind="skill", manifest=good_manifest, content="",
        test_report=None)
    check("l1scan-no-report-fail", scan4["passed"] is False
          and scan4["checks"]["tests_passed"] is False)
    # 扫描走状态机：通过进人工队列，失败直接拒
    item6 = eng6.submit_item("skill", "扫描 Skill", "author-6")
    eng6.submit_for_review(item6["id"], "author-6")
    out6 = eng6.run_l1_scan(item6["id"], manifest=good_manifest,
                            content="用法示例",
                            test_report="12 passed in 0.42s")
    check("l1scan-run-pass-pending-human",
          out6["item"]["state"] == "pending_human"
          and out6["scan"]["passed"] is True)
    check("l1scan-stored",
          len(eng6.get_l1_scans(item6["id"])) == 1
          and eng6.get_l1_scans(item6["id"])[0]["passed"] is True)
    item7 = eng6.submit_item("skill", "带密钥的 Skill", "author-7")
    eng6.submit_for_review(item7["id"], "author-7")
    out7 = eng6.run_l1_scan(item7["id"], manifest=good_manifest,
                            content="token = \"ghp_abcdefghij1234567890\"",
                            test_report="12 passed")
    check("l1scan-run-fail-auto-rejected",
          out7["item"]["state"] == "auto_rejected"
          and out7["scan"]["checks"]["secret_scan_ok"] is False)
    # 申诉队列列队
    act6 = eng6.apply_gradient("user-6", "G3", "x", "冻结原因", "noah",
                               "owner", "review", "rv-6")
    ap6 = eng6.file_appeal("action", act6["action_id"], "user-6", "申诉理由")
    listed = eng6.list_appeals(status="open")
    check("list-appeals-open-1",
          len(listed) == 1 and listed[0]["id"] == ap6["id"]
          and listed[0]["due_at_ms"] - listed[0]["created_at_ms"]
          == 14 * 86_400_000)
    eng6.decide_appeal(ap6["id"], "core-user-1", "reviewer", True, "成立")
    check("list-appeals-open-0-after-decide",
          eng6.list_appeals(status="open") == [])
    check("list-appeals-upheld-1",
          len(eng6.list_appeals(status="upheld")) == 1)

    print(f"\n自检完成：{len(PASSES)} 通过，{len(FAILURES)} 失败")
    return 1 if FAILURES else 0


if __name__ == "__main__":
    raise SystemExit(main())
