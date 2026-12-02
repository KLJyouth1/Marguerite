"""C1–C10 一致性校验（A4）的测试：报告式结果 + 空数据可跑 + 造假必红。

覆盖：
1. 沙箱 / 空数据：每条 C1–C10 都有一行 PASS/FAIL/SKIP + 原因；约束类
   （C1 触发器、C9 唯一键）给 PASS，数据类（C2/C3）给 SKIP（空数据
   不记 PASS），阶段 2–3 表未建给 SKIP + 表名 + 阶段；
2. 有数据且一致 → C2 PASS（余额 = 流水加总 + balance_after 链连续）；
3. 余额被人为改错 → C2 FAIL（对账必须检出，不是静默变绿）；
4. 现金分录借贷不相等 → C3 FAIL；
5. append-only 触发器被摘掉 → C1 FAIL；
6. format_report：C1–C10 各一行 + 汇总行；
7. CLI 脚本（scripts/finance_consistency_check.py）：空库退出码 0、
   输出十行校验；被改错的库退出码 1（FAIL 即任务失败）。
"""
from __future__ import annotations

import subprocess
import sys
from contextlib import closing
from pathlib import Path

from app.db import connect
from app import finance_consistency
from app.ecosystem.service import current_agreements
from app.multitenant.auth import AuthService
from app.multitenant.db import Database

PASSWORD = "test-password-123"
SCRIPT = Path(__file__).resolve().parents[1] / "scripts" / "finance_consistency_check.py"


def _conn(client):
    return closing(connect(client.app.state.settings.database_url))


def _register(client, email: str, org_name: str) -> dict:
    database = client.app.state.gateway_db or Database(client.app.state.settings.database_url)
    service = AuthService(
        database,
        privacy_salt=client.app.state.settings.privacy_salt,
        mail_mode="sandbox",
    )
    with _conn(client) as connection:
        agreements = [
            {"code": item["code"], "version": item["version"]}
            for item in current_agreements(connection, "register")
        ]
    return service.register(
        email=email, password=PASSWORD, org_name=org_name,
        device_name="pytest", client_ip="127.0.0.1",
        base_url="http://127.0.0.1", agreements=agreements,
    )


def _checks_by_id(report: dict) -> dict[str, dict]:
    return {check["id"]: check for check in report["checks"]}


def _write_consistent_rows(client, account) -> None:
    """写一致的积分账（充值 + 消耗各一笔，经 finance_ledger）。"""
    from app import finance_ledger

    with _conn(client) as connection:
        finance_ledger.record_manual_recharge(
            connection, org_id=account["org"]["id"], user_id=account["user"]["id"],
            points=100, amount_minor=200, business_id="sbx-cons-1", commit=False,
        )
        finance_ledger.consume_points(
            connection, org_id=account["org"]["id"], user_id=account["user"]["id"],
            # task_id 直接进幂等键段（consume_points 内部），键段内不许含 ':'，
            # 调用方须先清洗（见 finance_ledger.make_idempotency_key）——
            # 真实 relay 调用方同样只传去掉 ``relay:`` 前缀的 request 部分。
            task_id="req-cons-1", points=7,
            billing_snapshot={"model": "deepseek-flash", "points_charged": 7,
                              "pricing_version": "2026-11-30"},
            commit=False,
        )
        connection.commit()


# ---------------------------------------------------------------------------
# 1. 沙箱 / 空数据可跑，报告式结果
# ---------------------------------------------------------------------------


def test_checks_cover_c1_to_c10_on_sandbox_db(client):
    _register(client, "cons-empty@example.invalid", "Consistency Empty Org")
    with _conn(client) as connection:
        report = finance_consistency.run_consistency_checks(connection)
    checks = _checks_by_id(report)
    assert list(checks.keys()) == [f"C{i}" for i in range(1, 11)]
    assert [check["name"] for check in report["checks"]] == [
        "积分流水只追加", "积分余额 = 流水汇总", "现金复式借贷相等",
        "结算单金额 = 分成明细汇总", "提现金额 ≤ 可提余额",
        "退款金额 ≤ 原支付金额", "分成比例和为 100%",
        "订阅收入确认不超预收", "渠道单号唯一", "同一组织同一周期一结算单",
    ]
    # 每条都有原因（SKIP 必须解释，PASS 也要说明依据）。
    for check in report["checks"]:
        assert check["reason"], check
    summary = report["summary"]
    assert summary["pass"] + summary["fail"] + summary["skip"] == 10
    assert summary["fail"] == 0


def test_sandbox_statuses_are_honest(client):
    _register(client, "cons-status@example.invalid", "Consistency Status Org")
    with _conn(client) as connection:
        report = finance_consistency.run_consistency_checks(connection)
    checks = _checks_by_id(report)
    # 约束类在沙箱上真可验：触发器装了（C1）、唯一键在（C9）。
    assert checks["C1"]["status"] == "PASS"
    assert "触发器" in checks["C1"]["reason"]
    assert checks["C9"]["status"] == "PASS"
    # 数据类空数据 → SKIP（不记 PASS，不用 0 冒充校验过）。
    assert checks["C2"]["status"] == "SKIP"
    assert "空数据" in checks["C2"]["reason"]
    assert checks["C3"]["status"] == "SKIP"
    # 阶段 2–3 表未建 → SKIP + 表名 + 阶段。
    for check_id, table in (
        ("C4", "mt_settlements"), ("C5", "mt_payouts"), ("C6", "mt_refunds"),
        ("C7", "mt_revenue_share_rules"), ("C8", "mt_revenue_recognition"),
        ("C10", "mt_settlements"),
    ):
        assert checks[check_id]["status"] == "SKIP", check_id
        assert table in checks[check_id]["reason"], (check_id, checks[check_id]["reason"])
        assert "阶段" in checks[check_id]["reason"]


# ---------------------------------------------------------------------------
# 2–5. 有数据 / 造假必红
# ---------------------------------------------------------------------------


def test_c2_passes_with_consistent_rows(client):
    account = _register(client, "cons-ok@example.invalid", "Consistency OK Org")
    _write_consistent_rows(client, account)
    with _conn(client) as connection:
        report = finance_consistency.run_consistency_checks(connection)
    check = _checks_by_id(report)["C2"]
    assert check["status"] == "PASS", check
    assert check["details"]["org_count"] == 1
    assert check["details"]["row_count"] == 2


def test_c2_fails_on_tampered_balance(client):
    account = _register(client, "cons-bad@example.invalid", "Consistency Bad Org")
    _write_consistent_rows(client, account)
    with _conn(client) as connection:
        # 余额表是派生快照（非 append-only），人为改错 → 对账必须检出。
        connection.execute(
            "UPDATE mt_credit_accounts SET balance=999 WHERE org_id=?",
            (account["org"]["id"],),
        )
        connection.commit()
        report = finance_consistency.run_consistency_checks(connection)
    check = _checks_by_id(report)["C2"]
    assert check["status"] == "FAIL", check
    assert check["details"]["failures"][0]["balance"] == 999
    assert report["summary"]["fail"] >= 1


def test_c3_fails_on_unbalanced_cash_group(client):
    _register(client, "cons-cash@example.invalid", "Consistency Cash Org")
    from app import finance_ledger

    with _conn(client) as connection:
        finance_ledger.ensure_chart_of_accounts(connection, commit=False)
        account = connection.execute(
            "SELECT id FROM mt_accounts WHERE code='1002' AND owner_type='platform'"
        ).fetchone()
        account_id = account["id"]
        # 直接 INSERT（append-only 只拦 UPDATE/DELETE）：借 100 / 贷 50，
        # 借贷不相等 → C3 必须红。
        connection.execute(
            """INSERT INTO mt_ledger_entries
               (id,entry_group,account_id,org_id,direction,amount_minor,currency,
                reason,source_type,source_id,idempotency_key,balance_after_minor,
                actor_type,actor_id,memo,created_at_ms)
               VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)""",
            ("row-c3-debit", "grp-c3-bad", account_id, None, "debit", 100, "CNY",
             "测试：借贷不平", "order", "ord-c3", "key-c3-debit", 100,
             "system", "test", "", 1),
        )
        connection.execute(
            """INSERT INTO mt_ledger_entries
               (id,entry_group,account_id,org_id,direction,amount_minor,currency,
                reason,source_type,source_id,idempotency_key,balance_after_minor,
                actor_type,actor_id,memo,created_at_ms)
               VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)""",
            ("row-c3-credit", "grp-c3-bad", account_id, None, "credit", 50, "CNY",
             "测试：借贷不平", "order", "ord-c3", "key-c3-credit", 50,
             "system", "test", "", 1),
        )
        connection.commit()
        report = finance_consistency.run_consistency_checks(connection)
    check = _checks_by_id(report)["C3"]
    assert check["status"] == "FAIL", check
    assert check["details"]["failures"][0]["debit_minor"] == 100
    assert check["details"]["failures"][0]["credit_minor"] == 50


def test_c1_fails_when_append_only_trigger_missing(client):
    _register(client, "cons-trig@example.invalid", "Consistency Trigger Org")
    with _conn(client) as connection:
        connection.execute("DROP TRIGGER IF EXISTS mt_credit_ledger_no_delete")
        connection.commit()
        report = finance_consistency.run_consistency_checks(connection)
    check = _checks_by_id(report)["C1"]
    assert check["status"] == "FAIL", check
    assert "触发器" in check["reason"]


# ---------------------------------------------------------------------------
# 6. 报告格式
# ---------------------------------------------------------------------------


def test_format_report_one_line_per_check(client):
    _register(client, "cons-report@example.invalid", "Consistency Report Org")
    with _conn(client) as connection:
        report = finance_consistency.run_consistency_checks(connection)
    text = finance_consistency.format_report(report)
    lines = text.splitlines()
    assert len(lines) == 11  # C1–C10 十行 + 汇总一行
    for index, line in enumerate(lines[:10], start=1):
        assert line.startswith(f"C{index} "), line
        assert any(mark in line for mark in ("PASS", "FAIL", "SKIP")), line
        assert "——" in line, line
    assert lines[10].startswith("汇总: PASS=")


# ---------------------------------------------------------------------------
# 7. CLI 脚本（空库 0 / 造假库 1）
# ---------------------------------------------------------------------------


def test_cli_script_on_empty_database(tmp_path: Path):
    database = tmp_path / "empty.db"
    result = subprocess.run(
        [sys.executable, str(SCRIPT), "--database-url", f"sqlite:///{database.as_posix()}"],
        capture_output=True, text=True, encoding="utf-8", cwd=str(SCRIPT.parents[1]),
        timeout=120,
    )
    assert result.returncode == 0, result.stdout + result.stderr
    for index in range(1, 11):
        assert f"C{index} " in result.stdout, result.stdout
    assert "汇总:" in result.stdout
    # 空库：没有失败的检查项；全部 SKIP（表未建），如实输出。
    # 注意不能用 "FAIL" not in stdout——汇总行恒含 "FAIL=<计数>" 子串。
    assert "FAIL=0" in result.stdout, result.stdout
    assert not [line for line in result.stdout.splitlines()
                if line.startswith("C") and " FAIL " in line], result.stdout


def test_cli_script_exits_1_on_inconsistent_database(tmp_path: Path):
    from app.multitenant.util import now_ms

    database = tmp_path / "tampered.db"
    url = f"sqlite:///{database.as_posix()}"
    db = Database(url)
    db.migrate()
    with db.connection() as connection:
        connection.execute(
            "INSERT INTO mt_orgs(id,name,status,created_at_ms,updated_at_ms)"
            " VALUES('org-cons-cli','CLI 测试组织','active',1,1)"
        )
        connection.execute(
            "INSERT INTO mt_users(id,email,password_hash,status,created_at_ms,updated_at_ms)"
            " VALUES('user-cons-cli','cli@example.invalid','hash','active',1,1)"
        )
        # 造一笔不一致：流水 +200，但余额表写成 999（对账必红）。
        connection.execute(
            """INSERT INTO mt_credit_ledger
               (id,org_id,user_id,kind,delta,balance_after,idempotency_key,
                source_type,source_id,reason,created_at_ms)
               VALUES('row-cli-1','org-cons-cli','user-cons-cli','recharge',200,200,
                'recharge:cli-1','recharge','cli-1','CLI 造red测试',?)""",
            (now_ms(),),
        )
        connection.execute(
            """INSERT INTO mt_credit_accounts
               (org_id,balance,frozen,total_recharged,total_consumed,total_refunded,
                total_granted,version,currency,created_at_ms,updated_at_ms)
               VALUES('org-cons-cli',999,0,200,0,0,0,1,'CNY',1,1)"""
        )
    result = subprocess.run(
        [sys.executable, str(SCRIPT), "--database-url", url],
        capture_output=True, text=True, encoding="utf-8", cwd=str(SCRIPT.parents[1]),
        timeout=120,
    )
    assert result.returncode == 1, result.stdout + result.stderr
    assert "C2 FAIL" in result.stdout, result.stdout
