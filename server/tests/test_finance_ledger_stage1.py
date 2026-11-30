"""财务账本一阶段测试（server/tests/test_finance_ledger_stage1.py）。

覆盖：建表、幂等（10 次重复只记一次）、复式平衡、余额下限 0 与递延欠账
（结算扣到 0、缺口进 mt_deferred_debts、充值按时间顺序整笔抵扣、欠账
上限 500、开工门宽限 -50）、审计日志（8 类人工操作）、对账（余额 =
流水加总）、只追加触发器、合并决策（mt_cash_ledger 不另建表，现金分录
走 mt_ledger_entries）。

运行（轻量 harness，不需要 fastapi / 全量依赖）：
  cd server && python -m pytest tests/test_finance_ledger_stage1.py -q --noconftest
用 sqlite 内存库跑 001_init + 002_billing + 011_finance_ledger +
012_deferred_debts + 013_balance_floor_zero 五份迁移原文；未在真实
MySQL 上验证（见落地说明 §7，待宝塔机跑）。
"""
from __future__ import annotations

import importlib.util
import sqlite3
from pathlib import Path

import pytest

ROOT = Path(__file__).resolve().parents[1]  # server/
REPO = ROOT.parent
MIGRATIONS = (
    REPO / "server/app/multitenant/migrations/001_init.sql",
    REPO / "server/app/billing/migrations/002_billing.sql",
    REPO / "server/app/multitenant/migrations/011_finance_ledger.sql",
    REPO / "server/app/multitenant/migrations/012_deferred_debts.sql",
    REPO / "server/app/multitenant/migrations/013_balance_floor_zero.sql",
)


def _load_finance_ledger():
    path = ROOT / "app/finance_ledger.py"
    spec = importlib.util.spec_from_file_location("finance_ledger", path)
    module = importlib.util.module_from_spec(spec)
    spec.loader.exec_module(module)
    return module


fl = _load_finance_ledger()

ORG = "org-p4-test"
USER = "user-p4-test"


def _install_append_only_triggers(conn: sqlite3.Connection) -> None:
    # 与 app/multitenant/db.py::_install_append_only_triggers 同口径。
    for table in ("mt_credit_ledger", "mt_ledger_entries"):
        conn.execute(
            f"CREATE TRIGGER IF NOT EXISTS {table}_no_update BEFORE UPDATE ON {table} "
            f"BEGIN SELECT RAISE(ABORT,'{table} is append-only'); END"
        )
        conn.execute(
            f"CREATE TRIGGER IF NOT EXISTS {table}_no_delete BEFORE DELETE ON {table} "
            f"BEGIN SELECT RAISE(ABORT,'{table} is append-only'); END"
        )


@pytest.fixture()
def conn():
    connection = sqlite3.connect(":memory:")
    connection.row_factory = sqlite3.Row
    connection.execute("PRAGMA foreign_keys=ON")
    for path in MIGRATIONS:
        connection.executescript(path.read_text(encoding="utf-8"))
    _install_append_only_triggers(connection)
    connection.execute(
        "INSERT INTO mt_orgs(id,name,status,created_at_ms,updated_at_ms)"
        " VALUES(?,?,?,?,?)",
        (ORG, "P4 测试组织", "active", 1, 1),
    )
    connection.execute(
        "INSERT INTO mt_users(id,email,password_hash,status,created_at_ms,updated_at_ms)"
        " VALUES(?,?,?,?,?,?)",
        (USER, "p4-test@example.invalid", "hash", "active", 1, 1),
    )
    connection.commit()
    fl.ensure_chart_of_accounts(connection)
    yield connection
    connection.close()


def _balance(conn) -> int:
    row = conn.execute(
        "SELECT balance FROM mt_credit_accounts WHERE org_id=?", (ORG,)
    ).fetchone()
    return int(row["balance"]) if row else 0


def _open_debts(conn) -> list:
    return conn.execute(
        "SELECT * FROM mt_deferred_debts WHERE user_id=? AND status='open'"
        " ORDER BY created_at_ms, id",
        (USER,),
    ).fetchall()


def _open_debt_total(conn) -> int:
    row = conn.execute(
        "SELECT COALESCE(SUM(credits),0) AS t FROM mt_deferred_debts"
        " WHERE user_id=? AND status='open'",
        (USER,),
    ).fetchone()
    return int(row["t"])


def _credit_rows(conn) -> list:
    return conn.execute(
        "SELECT * FROM mt_credit_ledger WHERE org_id=? ORDER BY created_at_ms, id",
        (ORG,),
    ).fetchall()


# ---------------------------------------------------------------------------
# 建表与合并决策
# ---------------------------------------------------------------------------


def test_tables_created_and_cash_ledger_merged(conn):
    tables = {
        row[0]
        for row in conn.execute(
            "SELECT name FROM sqlite_master WHERE type='table'"
        ).fetchall()
    }
    assert "mt_credit_accounts" in tables
    assert "mt_credit_ledger" in tables
    assert "mt_chart_of_accounts" in tables
    # 合并决策：不另建 mt_cash_ledger；现金总账就是 002 的 mt_ledger_entries。
    assert "mt_cash_ledger" not in tables
    assert "mt_ledger_entries" in tables
    charts = conn.execute("SELECT COUNT(*) FROM mt_chart_of_accounts").fetchone()[0]
    assert charts == len(fl.CHART_OF_ACCOUNTS) == 13
    accounts = conn.execute(
        "SELECT COUNT(*) FROM mt_accounts WHERE owner_type='platform'"
    ).fetchone()[0]
    assert accounts == 13


def test_migration_wired_in_db_py():
    db_py = (REPO / "server/app/multitenant/db.py").read_text(encoding="utf-8")
    assert '"011_finance_ledger"' in db_py
    assert '"012_deferred_debts"' in db_py
    assert '"013_balance_floor_zero"' in db_py
    assert '"mt_credit_ledger"' in db_py


def test_idempotency_key_format():
    assert fl.make_idempotency_key("recharge", "ord-1") == "recharge:ord-1"
    assert (
        fl.make_idempotency_key("recharge", "ord-1", "prov-9")
        == "recharge:ord-1:prov-9"
    )
    with pytest.raises(fl.LedgerError):
        fl.make_idempotency_key("recharge", "a:b")


# ---------------------------------------------------------------------------
# 幂等：10 次重复只记一次
# ---------------------------------------------------------------------------


def test_recharge_replayed_10_times_counts_once(conn):
    results = [
        fl.record_manual_recharge(
            conn, org_id=ORG, user_id=USER, points=2000,
            amount_minor=4000, business_id="ord-10x",
        )
        for _ in range(10)
    ]
    assert results[0]["replayed"] is False
    assert all(r["replayed"] is True for r in results[1:])
    assert len(_credit_rows(conn)) == 1
    assert _balance(conn) == 2000
    assert results[0]["cash_recorded"] is False  # 未接真实支付，不记现金分录


def test_consume_replayed_10_times_counts_once(conn):
    fl.record_manual_recharge(
        conn, org_id=ORG, user_id=USER, points=2000,
        amount_minor=4000, business_id="ord-c1",
    )
    results = [
        fl.consume_points(conn, org_id=ORG, user_id=USER, task_id="task-10x", points=100)
        for _ in range(10)
    ]
    assert results[0]["replayed"] is False
    assert all(r["replayed"] is True for r in results[1:])
    assert len(_credit_rows(conn)) == 2
    assert _balance(conn) == 1900


def test_cash_group_replayed_10_times_counts_once(conn):
    entries = [("1002", "debit", 4000), ("2002", "credit", 4000)]
    results = [
        fl.post_cash_group(
            conn, org_id=ORG, entries=entries, business_type="recharge",
            business_id="ord-cash-10x", provider_order_id="sandbox-test-001",
            reason="沙箱演练：非真实收款",
        )
        for _ in range(10)
    ]
    assert results[0]["replayed"] is False
    assert all(r["replayed"] is True for r in results[1:])
    group = results[0]["entry_group"]
    rows = conn.execute(
        "SELECT * FROM mt_ledger_entries WHERE entry_group=?", (group,)
    ).fetchall()
    assert len(rows) == 2
    assert fl.verify_cash_group(conn, group)["ok"] is True


def test_same_business_id_different_kind_is_not_a_replay(conn):
    fl.record_manual_recharge(
        conn, org_id=ORG, user_id=USER, points=500,
        amount_minor=1000, business_id="biz-1",
    )
    fl.post_credit(
        conn, org_id=ORG, user_id=USER, kind="grant", delta=50,
        business_id="biz-1", reason="赠送",
    )
    assert len(_credit_rows(conn)) == 2  # 键含 kind，不同 kind 不互斥


# ---------------------------------------------------------------------------
# 复式平衡
# ---------------------------------------------------------------------------


def test_cash_group_unbalanced_rejected(conn):
    with pytest.raises(fl.LedgerError) as excinfo:
        fl.post_cash_group(
            conn, org_id=ORG,
            entries=[("1002", "debit", 4000), ("2002", "credit", 3999)],
            business_type="recharge", business_id="ord-unbalanced",
            reason="借贷不等",
        )
    assert excinfo.value.code == "CASH_UNBALANCED"
    assert conn.execute("SELECT COUNT(*) FROM mt_ledger_entries").fetchone()[0] == 0


def test_cash_group_bad_amount_rejected(conn):
    with pytest.raises(fl.LedgerError):
        fl.post_cash_group(
            conn, org_id=ORG,
            entries=[("1002", "debit", 0), ("2002", "credit", 0)],
            business_type="recharge", business_id="ord-zero",
            reason="0 元分录",
        )


# ---------------------------------------------------------------------------
# 余额下限 0 与递延欠账：结算扣到 0、缺口进欠账表、充值按序抵扣、上限 500
# ---------------------------------------------------------------------------


def test_consume_floors_at_zero_and_defers_shortfall(conn):
    fl.record_manual_recharge(
        conn, org_id=ORG, user_id=USER, points=100,
        amount_minor=200, business_id="ord-ov",
    )
    result = fl.consume_points(
        conn, org_id=ORG, user_id=USER, task_id="task-ov-1", points=400
    )
    assert result["balance_after"] == 0  # 结算扣到 0 为止，余额永不为负
    assert result["charged_points"] == 100
    assert result["deferred_credits"] == 300  # 缺口进欠账表
    assert result["debt_recorded"] is True
    assert result["debt_points"] == 300
    assert _balance(conn) == 0
    debts = _open_debts(conn)
    assert len(debts) == 1
    assert debts[0]["credits"] == 300
    assert debts[0]["source_task_id"] == "task-ov-1"
    assert debts[0]["status"] == "open"
    # 对账仍成立：流水 delta 只记净变动（-100），余额 = 流水加总。
    assert fl.verify_credit_balance(conn, ORG)["ok"] is True


def test_consume_zero_balance_fully_deferred_and_replayed(conn):
    first = fl.consume_points(
        conn, org_id=ORG, user_id=USER, task_id="task-zero", points=80
    )
    assert first["balance_after"] == 0
    assert first["charged_points"] == 0
    assert first["deferred_credits"] == 80
    assert first["row"] is None  # 实扣为 0，不写流水行
    second = fl.consume_points(
        conn, org_id=ORG, user_id=USER, task_id="task-zero", points=80
    )
    assert second["replayed"] is True  # 幂等凭同一 source_task_id 的欠账行识别
    assert second["deferred_credits"] == 80
    assert len(_open_debts(conn)) == 1  # 同一来源只记一次
    assert _balance(conn) == 0


def test_deferred_cap_500_then_blocked(conn):
    result = fl.consume_points(
        conn, org_id=ORG, user_id=USER, task_id="task-cap-1", points=500
    )
    assert result["balance_after"] == 0
    assert result["deferred_credits"] == 500
    assert _open_debt_total(conn) == 500
    with pytest.raises(fl.LedgerError) as excinfo:
        fl.consume_points(
            conn, org_id=ORG, user_id=USER, task_id="task-cap-2", points=1
        )
    assert excinfo.value.code == "DEBT_LIMIT_EXCEEDED"
    assert _balance(conn) == 0  # 拒绝的扣费未入账
    assert _open_debt_total(conn) == 500  # 拒绝的缺口未记欠账


def test_can_start_task_gate_is_grace_minus_50(conn):
    fl.record_manual_recharge(
        conn, org_id=ORG, user_id=USER, points=100,
        amount_minor=200, business_id="ord-gate",
    )
    gate = fl.can_start_task(conn, ORG, 150)
    assert gate["allowed"] is True  # 100-150=-50：宽限内放行
    assert gate["is_grace"] is True
    assert gate["grace_allowance_points"] == 50
    assert gate["balance_floor"] == 0
    assert fl.can_start_task(conn, ORG, 151)["allowed"] is False  # -51 超出宽限
    fl.consume_points(conn, org_id=ORG, user_id=USER, task_id="task-g1", points=100)
    assert _balance(conn) == 0
    # 余额归零后仍可凭宽限开工一次（预估 ≤ 50）；51 分则拦截。
    # 欠账上限 500 不由本函数执行（签名无 user_id，见 can_start_task 文档），
    # 由 relay 预检按用户查未结欠账；此处只断言余额侧的宽限门。
    assert fl.can_start_task(conn, ORG, 50)["allowed"] is True
    assert fl.can_start_task(conn, ORG, 51)["allowed"] is False


def test_recharge_settles_oldest_first_whole_rows_only(conn):
    fl.consume_points(conn, org_id=ORG, user_id=USER, task_id="task-d1", points=300)
    fl.consume_points(conn, org_id=ORG, user_id=USER, task_id="task-d2", points=200)
    assert _open_debt_total(conn) == 500
    # 充值 400：先结清最早的 300，剩 100 不够整笔结清 200，停住、记入余额。
    result = fl.record_manual_recharge(
        conn, org_id=ORG, user_id=USER, points=400,
        amount_minor=800, business_id="ord-payback-1",
    )
    assert result["balance_after"] == 100
    assert result["debt_offset_points"] == 300
    assert result["settled_credits"] == 300
    assert [d["credits"] for d in result["settled_debts"]] == [300]
    assert _open_debt_total(conn) == 200
    rows = conn.execute(
        "SELECT source_task_id, status FROM mt_deferred_debts"
        " WHERE user_id=? ORDER BY created_at_ms",
        (USER,),
    ).fetchall()
    assert [(r["source_task_id"], r["status"]) for r in rows] == [
        ("task-d1", "settled"),
        ("task-d2", "open"),
    ]
    # 再充值 200：结清剩下的 200，剩余为 0，不写流水行、余额不动。
    result2 = fl.record_manual_recharge(
        conn, org_id=ORG, user_id=USER, points=200,
        amount_minor=400, business_id="ord-payback-2",
    )
    assert result2["row"] is None
    assert result2["balance_after"] == 100
    assert result2["settled_credits"] == 200
    assert _open_debt_total(conn) == 0
    assert fl.verify_credit_balance(conn, ORG)["ok"] is True


def test_refund_cannot_overdraft(conn):
    fl.record_manual_recharge(
        conn, org_id=ORG, user_id=USER, points=100,
        amount_minor=200, business_id="ord-rf",
    )
    with pytest.raises(fl.LedgerError) as excinfo:
        fl.post_credit(
            conn, org_id=ORG, user_id=USER, kind="refund", delta=-200,
            business_id="ord-rf", reason="退款扣积分",
        )
    assert excinfo.value.code == "REFUND_OVERDRAFT"
    assert _balance(conn) == 100


def test_reversal_cannot_drive_balance_negative(conn):
    first = fl.record_manual_recharge(
        conn, org_id=ORG, user_id=USER, points=100,
        amount_minor=200, business_id="ord-rev-neg",
    )
    fl.consume_points(conn, org_id=ORG, user_id=USER, task_id="task-rn", points=100)
    assert _balance(conn) == 0
    with pytest.raises(fl.LedgerError) as excinfo:
        fl.reverse_credit(
            conn, org_id=ORG, user_id=USER, original_id=first["row"]["id"],
            business_id="rev-neg-1", reason="冲正已消费的充值",
            actor_id="admin-p4",
        )
    assert excinfo.value.code == "BALANCE_FLOOR_ZERO"
    assert _balance(conn) == 0


def test_negative_grant_rejected_by_floor(conn):
    with pytest.raises(fl.LedgerError) as excinfo:
        fl.post_credit(
            conn, org_id=ORG, user_id=USER, kind="grant", delta=-50,
            business_id="biz-neg-grant", reason="负数赠送",
        )
    assert excinfo.value.code == "BALANCE_FLOOR_ZERO"
    assert _balance(conn) == 0


def test_013_checks_reject_negative_balance_writes(conn):
    fl.record_manual_recharge(
        conn, org_id=ORG, user_id=USER, points=100,
        amount_minor=200, business_id="ord-013",
    )
    with pytest.raises(Exception):  # CHECK (balance >= 0)：余额表写负即拒
        conn.execute("UPDATE mt_credit_accounts SET balance=-1 WHERE org_id=?", (ORG,))
    conn.rollback()
    with pytest.raises(Exception):  # CHECK (balance_after >= 0)：流水写负即拒
        conn.execute(
            "INSERT INTO mt_credit_ledger"
            "(id,org_id,user_id,kind,delta,balance_after,idempotency_key,"
            " source_type,source_id,reason,created_at_ms)"
            " VALUES(?,?,?,?,?,?,?,?,?,?,?,?)",
            ("neg-row", ORG, USER, "grant", -1, -1, "grant:neg-row",
             "grant", "neg-row", "负快照", 999),
        )
    conn.rollback()
    assert _balance(conn) == 100


# ---------------------------------------------------------------------------
# 冲正：只追加，不改原行
# ---------------------------------------------------------------------------


def test_reversal_appends_and_original_untouched(conn):
    first = fl.record_manual_recharge(
        conn, org_id=ORG, user_id=USER, points=2000,
        amount_minor=4000, business_id="ord-rev",
    )
    original_id = first["row"]["id"]
    fl.reverse_credit(
        conn, org_id=ORG, user_id=USER, original_id=original_id,
        business_id="rev-1", reason="记错账冲正",
        actor_id="admin-p4",
    )
    rows = _credit_rows(conn)
    assert len(rows) == 2
    original = [r for r in rows if r["id"] == original_id][0]
    assert original["delta"] == 2000  # 原行一字未改
    assert _balance(conn) == 0
    assert fl.verify_credit_balance(conn, ORG)["ok"] is True


# ---------------------------------------------------------------------------
# 只追加：UPDATE / DELETE 被触发器禁掉
# ---------------------------------------------------------------------------


def test_append_only_triggers_block_update_delete(conn):
    fl.record_manual_recharge(
        conn, org_id=ORG, user_id=USER, points=2000,
        amount_minor=4000, business_id="ord-ao",
    )
    row_id = _credit_rows(conn)[0]["id"]
    with pytest.raises(Exception):
        conn.execute("UPDATE mt_credit_ledger SET delta=1 WHERE id=?", (row_id,))
    with pytest.raises(Exception):
        conn.execute("DELETE FROM mt_credit_ledger WHERE id=?", (row_id,))
    conn.rollback()
    assert len(_credit_rows(conn)) == 1

    fl.post_cash_group(
        conn, org_id=ORG,
        entries=[("1002", "debit", 4000), ("2002", "credit", 4000)],
        business_type="recharge", business_id="ord-ao-cash",
        provider_order_id="sandbox-test-002", reason="沙箱演练：非真实收款",
    )
    entry_id = conn.execute(
        "SELECT id FROM mt_ledger_entries LIMIT 1"
    ).fetchone()[0]
    with pytest.raises(Exception):
        conn.execute("UPDATE mt_ledger_entries SET amount_minor=1 WHERE id=?", (entry_id,))
    with pytest.raises(Exception):
        conn.execute("DELETE FROM mt_ledger_entries WHERE id=?", (entry_id,))
    conn.rollback()


# ---------------------------------------------------------------------------
# 审计日志：8 类人工操作
# ---------------------------------------------------------------------------


@pytest.mark.parametrize("action", fl.AUDIT_ACTIONS)
def test_audit_covers_all_eight_actions(conn, action):
    assert len(fl.AUDIT_ACTIONS) == 8  # 设计稿写“七类”实列 8 项，见落地说明
    result = fl.write_audit(
        conn, org_id=ORG, actor_type="admin", actor_id="admin-p4",
        action=action, object_type="mt_credit_ledger", object_id="obj-1",
        before={"balance": 100}, after={"balance": 200},
    )
    row = conn.execute(
        "SELECT * FROM mt_audit_log WHERE id=?", (result["id"],)
    ).fetchone()
    assert row is not None
    assert row["actor_id"] == "admin-p4"
    assert row["before_json"] is not None and row["after_json"] is not None


def test_audit_requires_before_and_after(conn):
    with pytest.raises(fl.LedgerError) as excinfo:
        fl.write_audit(
            conn, org_id=ORG, actor_type="admin", actor_id="admin-p4",
            action="credit_adjust", object_type="mt_credit_ledger",
            object_id="obj-1", before=None, after={"balance": 200},
        )
    assert excinfo.value.code == "AUDIT_BEFORE_AFTER_REQUIRED"
    with pytest.raises(fl.LedgerError):
        fl.write_audit(
            conn, org_id=ORG, actor_type="admin", actor_id="admin-p4",
            action="not_a_real_action", object_type="mt_credit_ledger",
            object_id="obj-1", before={}, after={},
        )


# ---------------------------------------------------------------------------
# 对账：余额 = 流水逐行加总
# ---------------------------------------------------------------------------


def test_verify_balance_matches_ledger_sum(conn):
    fl.record_manual_recharge(
        conn, org_id=ORG, user_id=USER, points=2000,
        amount_minor=4000, business_id="ord-v1",
    )
    fl.consume_points(conn, org_id=ORG, user_id=USER, task_id="task-v1", points=700)
    fl.post_credit(
        conn, org_id=ORG, user_id=USER, kind="grant", delta=50,
        business_id="grant-v1", reason="赠送",
    )
    report = fl.verify_credit_balance(conn, ORG)
    assert report["ok"] is True
    assert report["balance"] == 1350
    assert report["ledger_sum"] == 1350
    assert report["chain_ok"] is True
    assert report["row_count"] == 3


def test_verify_balance_detects_tampered_snapshot(conn):
    fl.record_manual_recharge(
        conn, org_id=ORG, user_id=USER, points=2000,
        amount_minor=4000, business_id="ord-v2",
    )
    # 余额表是快照、允许更新：人为改错余额，对账必须检出。
    conn.execute("UPDATE mt_credit_accounts SET balance=999 WHERE org_id=?", (ORG,))
    conn.commit()
    report = fl.verify_credit_balance(conn, ORG)
    assert report["ok"] is False
    assert report["balance"] == 999
    assert report["ledger_sum"] == 2000


def test_list_credit_ledger_empty_returns_no_zeros(conn):
    result = fl.list_credit_ledger(conn, ORG)
    assert result["items"] == []
    assert result["has_more"] is False


# ---------------------------------------------------------------------------
# 校验：0 变动、计费快照误用
# ---------------------------------------------------------------------------


def test_zero_delta_rejected(conn):
    with pytest.raises(fl.LedgerError) as excinfo:
        fl.post_credit(
            conn, org_id=ORG, user_id=USER, kind="grant", delta=0,
            business_id="biz-zero", reason="无变动",
        )
    assert excinfo.value.code == "CREDIT_DELTA_INVALID"


def test_billing_snapshot_only_for_consume(conn):
    with pytest.raises(fl.LedgerError) as excinfo:
        fl.post_credit(
            conn, org_id=ORG, user_id=USER, kind="recharge", delta=100,
            business_id="biz-snap", reason="充值",
            billing_snapshot={"model": "DeepSeek-V4.1-Flash"},
        )
    assert excinfo.value.code == "BILLING_SNAPSHOT_MISUSE"
