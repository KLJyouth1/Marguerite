"""财务数据模型 C1–C10 一致性校验（只读，报告式输出）。

依据：docs/design/financial-data-model-2026-11-30.md §3.2（C1–C10 清单）。
本模块是「校验任务」的可执行载体：同一套检查既能被 pytest 调
（tests/test_finance_consistency.py），也能被 CLI 调
（scripts/finance_consistency_check.py），还能被未来的定时对账任务调。

诚实口径（与仓库惯例一致，绝不静默变绿）：
- 每条检查一行 ``PASS / FAIL / SKIP``，SKIP 必须带原因（表未建 / 空数据 /
  方言无法内省），绝不把 SKIP 记成 PASS；
- 检查全部只读：不写账、不修账、不触发任何额度授予（ensure_period）；
- 对空库 / 沙箱数据可跑：无数据时按各条口径给 PASS（约束类，如 C1/C9）
  或 SKIP（数据类，如 C2/C3），原因如实写明；
- 阶段 2–3 的表（mt_settlements / mt_payouts / mt_refunds /
  mt_revenue_share_* / mt_revenue_recognition / mt_payments，见数据模型
  §5.1 三步演进）尚未建：对应检查项 SKIP + 原因「表未建」，不编造、
  不假装已校验。表落地后在这些检查里补真实现，不改报告结构。

判定细则（每条对应数据模型 §3.2 的一行）：
- C1 积分流水只追加：mt_credit_ledger 的 append-only 触发器已安装
  （db.py _install_append_only_triggers 统一装；SQLite RAISE(ABORT)，
  MySQL 翻译为 SIGNAL SQLSTATE '45000'）。触发器实际拦截行为由
  tests/test_finance_ledger_stage1.py::test_append_only_triggers_block_update_delete
  钉死，本检查只做存在性内省（在任何数据上都能跑，不改数据）。
- C2 积分余额 = 流水汇总：逐组织校验 mt_credit_accounts.balance ==
  SUM(delta) 且 balance_after 逐笔连续（复用 finance_ledger.verify_credit_balance）。
- C3 现金复式借贷相等：mt_ledger_entries 按 entry_group 分组，
  每组 debit 合计 == credit 合计且至少两行（单边分录拒绝入账）。
- C4 结算单金额 = 分成明细汇总：mt_settlements / mt_revenue_share_details
  （阶段 3）未建 → SKIP。
- C5 提现金额 ≤ 可提余额：mt_payouts（阶段 3）未建 → SKIP。
- C6 退款金额 ≤ 原支付金额：mt_refunds（阶段 2）未建 → SKIP。
- C7 分成比例和为 100%：mt_revenue_share_rules / details（阶段 3）未建 → SKIP。
- C8 订阅收入确认不超预收：mt_revenue_recognition（阶段 3）未建 → SKIP。
- C9 渠道单号唯一：mt_orders 的 UNIQUE (provider,provider_order_id)
  约束存在（001_init.sql 已有），回调去重表 mt_payment_events
  (provider,event_id) 主键存在；mt_payments（阶段 2）未建，仅作备注。
- C10 同一组织同一周期一结算单：mt_settlements（阶段 3）未建 → SKIP。

调用约定：``conn`` 与 ``app.finance_ledger`` 同一鸭子口径
（execute(sql, params) 返回带 fetchone/fetchall 的游标）。
"""
from __future__ import annotations

import json
import time

__all__ = ["run_consistency_checks", "format_report", "CHECK_DEFS"]

# 每条检查的固定口径（id → 名称），与数据模型 §3.2 的表一一对应。
CHECK_DEFS = (
    ("C1", "积分流水只追加"),
    ("C2", "积分余额 = 流水汇总"),
    ("C3", "现金复式借贷相等"),
    ("C4", "结算单金额 = 分成明细汇总"),
    ("C5", "提现金额 ≤ 可提余额"),
    ("C6", "退款金额 ≤ 原支付金额"),
    ("C7", "分成比例和为 100%"),
    ("C8", "订阅收入确认不超预收"),
    ("C9", "渠道单号唯一"),
    ("C10", "同一组织同一周期一结算单"),
)

# 阶段边界（数据模型 §5.1）：这些表属于第 2/3 步，尚未落地。
_STAGE2_TABLES = ("mt_credit_orders", "mt_payments", "mt_refunds")
_STAGE3_TABLES = (
    "mt_revenue_share_rules", "mt_revenue_share_details", "mt_settlements",
    "mt_payouts", "mt_reconciliations", "mt_exceptions", "mt_risk_events",
    "mt_subscriptions", "mt_revenue_recognition",
)

_STATUS_PASS = "PASS"
_STATUS_FAIL = "FAIL"
_STATUS_SKIP = "SKIP"


def _now_ms() -> int:
    return int(time.time() * 1000)


def _result(check_id: str, status: str, reason: str, **details) -> dict:
    return {
        "id": check_id,
        "name": dict(CHECK_DEFS)[check_id],
        "status": status,
        "reason": reason,
        "details": details,
    }


def _table_exists(conn, table: str) -> bool | None:
    """表是否存在；无法内省（方言不支持 sqlite_master）返回 None。"""
    try:
        row = conn.execute(
            "SELECT COUNT(*) AS n FROM sqlite_master WHERE type='table' AND name=?",
            (table,),
        ).fetchone()
    except Exception:
        return None
    return bool(row and row["n"])


def _triggers_exist(conn, table: str) -> bool | None:
    """append-only 触发器对（no_update / no_delete）是否都已安装。"""
    try:
        rows = conn.execute(
            "SELECT name FROM sqlite_master WHERE type='trigger' AND name IN (?,?)",
            (f"{table}_no_update", f"{table}_no_delete"),
        ).fetchall()
    except Exception:
        return None
    names = {row["name"] for row in rows}
    return f"{table}_no_update" in names and f"{table}_no_delete" in names


def _unique_columns(conn, table: str, columns: tuple[str, ...]) -> bool | None:
    """表上是否存在覆盖给定列集的 UNIQUE 约束（经索引内省）。"""
    try:
        rows = conn.execute(f"PRAGMA index_list({table})").fetchall()
    except Exception:
        return None
    for row in rows:
        # sqlite：unique 列为 1 的是唯一索引（含 UNIQUE 约束与显式索引）。
        if not row["unique"]:
            continue
        name = row["name"]
        try:
            cols = conn.execute(f"PRAGMA index_info({name})").fetchall()
        except Exception:
            return None
        covered = tuple(str(col["name"]) for col in cols)
        if covered == columns or covered == columns[::-1]:
            return True
    return False


# ---------------------------------------------------------------------------
# C1–C10 逐条实现
# ---------------------------------------------------------------------------


def _check_c1(conn) -> dict:
    exists = _table_exists(conn, "mt_credit_ledger")
    if exists is None:
        return _result(
            "C1", _STATUS_SKIP, "无法内省（方言不支持 sqlite_master）；触发器拦截行为另见 test_finance_ledger_stage1"
        )
    if not exists:
        return _result("C1", _STATUS_SKIP, "表 mt_credit_ledger 未建（迁移 011 未应用）")
    wired = _triggers_exist(conn, "mt_credit_ledger")
    if wired is None:
        return _result("C1", _STATUS_SKIP, "无法内省触发器（方言不支持）")
    if not wired:
        return _result(
            "C1", _STATUS_FAIL,
            "mt_credit_ledger 缺 append-only 触发器：UPDATE/DELETE 未被拦截"
            "（应经 db.py 的 _install_append_only_triggers 统一安装）",
        )
    return _result(
        "C1", _STATUS_PASS,
        "mt_credit_ledger 的 no_update/no_delete 触发器已安装；实际拦截行为由"
        " test_finance_ledger_stage1.py::test_append_only_triggers_block_update_delete 钉死",
    )


def _check_c2(conn) -> dict:
    if _table_exists(conn, "mt_credit_ledger") is False or _table_exists(conn, "mt_credit_accounts") is False:
        return _result("C2", _STATUS_SKIP, "积分账本表未建（迁移 011 未应用）")
    try:
        ledger_orgs = {
            str(row["org_id"])
            for row in conn.execute("SELECT DISTINCT org_id FROM mt_credit_ledger").fetchall()
        }
        account_orgs = {
            str(row["org_id"])
            for row in conn.execute("SELECT org_id FROM mt_credit_accounts").fetchall()
        }
    except Exception as exc:  # noqa: BLE001 - 内省失败按 SKIP 如实上报，不伪装通过
        return _result("C2", _STATUS_SKIP, f"无法读取积分账本：{type(exc).__name__}")
    orgs = sorted(ledger_orgs | account_orgs)
    if not orgs:
        return _result("C2", _STATUS_SKIP, "空数据：无积分账户与流水（校验无对象，不记 PASS）")
    from app import finance_ledger

    failures: list[dict] = []
    rows_checked = 0
    for org_id in orgs:
        report = finance_ledger.verify_credit_balance(conn, org_id)
        rows_checked += int(report.get("row_count") or 0)
        if not report.get("ok"):
            failures.append({
                "org_id": org_id,
                "balance": report.get("balance"),
                "ledger_sum": report.get("ledger_sum"),
                "first_bad_row": report.get("first_bad_row"),
            })
    if failures:
        return _result(
            "C2", _STATUS_FAIL,
            f"{len(failures)} 个组织的余额不等于流水加总或 balance_after 链断裂",
            org_count=len(orgs), row_count=rows_checked, failures=failures[:10],
        )
    return _result(
        "C2", _STATUS_PASS,
        f"{len(orgs)} 个组织逐一校验：balance == SUM(delta) 且 balance_after 逐笔连续",
        org_count=len(orgs), row_count=rows_checked,
    )


def _check_c3(conn) -> dict:
    if _table_exists(conn, "mt_ledger_entries") is False:
        return _result("C3", _STATUS_SKIP, "现金总账表 mt_ledger_entries 未建（002_billing 未应用）")
    try:
        rows = conn.execute(
            """SELECT entry_group,
                      SUM(CASE WHEN direction='debit' THEN amount_minor ELSE 0 END) AS debit_minor,
                      SUM(CASE WHEN direction='credit' THEN amount_minor ELSE 0 END) AS credit_minor,
                      COUNT(*) AS n
               FROM mt_ledger_entries GROUP BY entry_group"""
        ).fetchall()
    except Exception as exc:  # noqa: BLE001
        return _result("C3", _STATUS_SKIP, f"无法读取现金总账：{type(exc).__name__}")
    if not rows:
        return _result("C3", _STATUS_SKIP, "空数据：无现金分录（校验无对象，不记 PASS）")
    bad = [
        {
            "entry_group": row["entry_group"],
            "debit_minor": int(row["debit_minor"]),
            "credit_minor": int(row["credit_minor"]),
            "row_count": int(row["n"]),
        }
        for row in rows
        if int(row["debit_minor"]) != int(row["credit_minor"]) or int(row["n"]) < 2
    ]
    if bad:
        return _result(
            "C3", _STATUS_FAIL,
            f"{len(bad)} 组分录借贷不相等或是单边分录（<2 行）",
            group_count=len(rows), failures=bad[:10],
        )
    return _result(
        "C3", _STATUS_PASS,
        f"{len(rows)} 组分录逐一校验：借方合计 == 贷方合计且每组至少两行",
        group_count=len(rows),
    )


def _skip_for_missing_tables(conn, check_id: str, tables: tuple[str, ...], stage: str) -> dict | None:
    """阶段 2/3 表缺失时的统一 SKIP（表存在时返回 None，调用方跑真实现）。"""
    for table in tables:
        exists = _table_exists(conn, table)
        if exists is None:
            return _result(check_id, _STATUS_SKIP, f"无法内省 {table}（方言不支持 sqlite_master）")
        if not exists:
            return _result(check_id, _STATUS_SKIP, f"表 {table} 未建（{stage}，数据模型 §5.1 三步演进未到）")
    return None


def _check_c4(conn) -> dict:
    skipped = _skip_for_missing_tables(
        conn, "C4", ("mt_settlements", "mt_revenue_share_details"), "阶段 3"
    )
    if skipped is not None:
        return skipped
    # 表已建（阶段 3 落地后走真实现）：结算单三列金额 == 本期该创作者
    # status='settled' 明细对应列之和（数据模型 C4）。
    rows = conn.execute(
        """SELECT s.id AS id, s.gross_minor AS gross, s.platform_minor AS platform,
                  s.payable_minor AS payable,
                  COALESCE(SUM(d.gross_minor),0) AS d_gross,
                  COALESCE(SUM(d.platform_minor),0) AS d_platform,
                  COALESCE(SUM(d.creator_minor),0) AS d_creator
           FROM mt_settlements s
           LEFT JOIN mt_revenue_share_details d
             ON d.settlement_id=s.id AND d.status='settled'
           GROUP BY s.id"""
    ).fetchall()
    bad = [
        {
            "settlement_id": row["id"],
            "gross_minor": (row["gross"], row["d_gross"]),
            "platform_minor": (row["platform"], row["d_platform"]),
            "payable_minor": (row["payable"], row["d_creator"]),
        }
        for row in rows
        if (int(row["gross"]) != int(row["d_gross"])
            or int(row["platform"]) != int(row["d_platform"])
            or int(row["payable"]) != int(row["d_creator"]))
    ]
    if bad:
        return _result(
            "C4", _STATUS_FAIL,
            f"{len(bad)} 张结算单金额不等于分成明细汇总",
            settlement_count=len(rows), failures=bad[:10],
        )
    if not rows:
        return _result("C4", _STATUS_SKIP, "空数据：无结算单（校验无对象，不记 PASS）")
    return _result(
        "C4", _STATUS_PASS,
        f"{len(rows)} 张结算单逐一校验：gross/platform/payable == 已结算明细对应列之和",
        settlement_count=len(rows),
    )


def _check_c5(conn) -> dict:
    return _skip_for_missing_tables(conn, "C5", ("mt_payouts",), "阶段 3") or _result(
        "C5", _STATUS_SKIP,
        "mt_payouts 已建但可提余额勾稽（已结算 creator_minor − 未到账提现）尚未实现："
        "须随阶段 3 结算流程一起落地，本批不假装已校验",
    )


def _check_c6(conn) -> dict:
    return _skip_for_missing_tables(conn, "C6", ("mt_refunds",), "阶段 2") or _result(
        "C6", _STATUS_SKIP,
        "mt_refunds 已建但累计退款 ≤ 原支付金额的逐单勾稽尚未实现："
        "须随阶段 2 退款流程一起落地，本批不假装已校验",
    )


def _check_c7(conn) -> dict:
    skipped = _skip_for_missing_tables(
        conn, "C7", ("mt_revenue_share_rules", "mt_revenue_share_details"), "阶段 3"
    )
    if skipped is not None:
        return skipped
    bad_rules = conn.execute(
        """SELECT id, platform_share_bp, creator_share_bp FROM mt_revenue_share_rules
           WHERE platform_share_bp + creator_share_bp <> 10000 OR active NOT IN (0,1)"""
    ).fetchall()
    if bad_rules:
        return _result(
            "C7", _STATUS_FAIL,
            f"{len(bad_rules)} 条分成规则比例之和不为 10000bp",
            failures=[dict(row) for row in bad_rules[:10]],
        )
    bad_details = conn.execute(
        """SELECT id, gross_minor, platform_minor, creator_minor FROM mt_revenue_share_details
           WHERE platform_minor + creator_minor <> gross_minor"""
    ).fetchall()
    if bad_details:
        return _result(
            "C7", _STATUS_FAIL,
            f"{len(bad_details)} 条分成明细 platform+creator <> gross",
            failures=[dict(row) for row in bad_details[:10]],
        )
    rule_count = int(
        conn.execute("SELECT COUNT(*) AS n FROM mt_revenue_share_rules").fetchone()["n"]
    )
    detail_count = int(
        conn.execute("SELECT COUNT(*) AS n FROM mt_revenue_share_details").fetchone()["n"]
    )
    if rule_count + detail_count == 0:
        return _result("C7", _STATUS_SKIP, "空数据：无分成规则与明细（校验无对象，不记 PASS）")
    return _result(
        "C7", _STATUS_PASS,
        f"{rule_count} 条规则 + {detail_count} 条明细校验：比例和为 10000bp 且金额拆分闭合",
        rule_count=rule_count, detail_count=detail_count,
    )


def _check_c8(conn) -> dict:
    return _skip_for_missing_tables(conn, "C8", ("mt_revenue_recognition",), "阶段 3") or _result(
        "C8", _STATUS_SKIP,
        "mt_revenue_recognition 已建但累计确认 ≤ 实收金额的勾稽尚未实现："
        "须随阶段 3 收入确认流程一起落地，本批不假装已校验",
    )


def _check_c9(conn) -> dict:
    if _table_exists(conn, "mt_orders") is False:
        return _result("C9", _STATUS_SKIP, "订单表 mt_orders 未建（001_init 未应用）")
    orders_unique = _unique_columns(conn, "mt_orders", ("provider", "provider_order_id"))
    if orders_unique is None:
        return _result("C9", _STATUS_SKIP, "无法内省 mt_orders 的唯一约束（方言不支持 PRAGMA）")
    if not orders_unique:
        return _result(
            "C9", _STATUS_FAIL, "mt_orders 缺 UNIQUE (provider,provider_order_id) 约束"
        )
    if _table_exists(conn, "mt_payment_events") is False:
        return _result("C9", _STATUS_FAIL, "回调去重表 mt_payment_events 未建（001_init 应有）")
    # mt_payment_events 的 (provider,event_id) 是主键：sqlite 的 PRAGMA
    # index_list 会给出 sqlite_autoindex（unique=1），同一内省口径即可复用。
    events_unique = _unique_columns(conn, "mt_payment_events", ("provider", "event_id"))
    if events_unique is None:
        return _result("C9", _STATUS_SKIP, "无法内省 mt_payment_events 的主键（方言不支持 PRAGMA）")
    if not events_unique:
        return _result("C9", _STATUS_FAIL, "mt_payment_events 缺 (provider,event_id) 唯一约束")
    payments_built = _table_exists(conn, "mt_payments")
    note = (
        "mt_payments（阶段 2）未建：渠道单号唯一性暂由 mt_orders 承担"
        if payments_built is False
        else "mt_payments 已建"
    )
    return _result(
        "C9", _STATUS_PASS,
        f"mt_orders 的 (provider,provider_order_id) 与 mt_payment_events 的"
        f" (provider,event_id) 唯一约束都在；{note}",
    )


def _check_c10(conn) -> dict:
    skipped = _skip_for_missing_tables(conn, "C10", ("mt_settlements",), "阶段 3")
    if skipped is not None:
        return skipped
    rows = conn.execute(
        """SELECT seller_org_id, period_start_ms, COUNT(*) AS n FROM mt_settlements
           GROUP BY seller_org_id, period_start_ms HAVING COUNT(*) > 1"""
    ).fetchall()
    if rows:
        return _result(
            "C10", _STATUS_FAIL,
            f"{len(rows)} 个 (创作者,周期) 出现多张结算单（UNIQUE 约束应已拦住，属异常）",
            failures=[dict(row) for row in rows[:10]],
        )
    count = int(conn.execute("SELECT COUNT(*) AS n FROM mt_settlements").fetchone()["n"])
    if count == 0:
        return _result("C10", _STATUS_SKIP, "空数据：无结算单（校验无对象，不记 PASS）")
    return _result(
        "C10", _STATUS_PASS,
        f"{count} 张结算单逐一校验：同一 (创作者,周期) 至多一张",
        settlement_count=count,
    )


_CHECKS = (
    _check_c1, _check_c2, _check_c3, _check_c4, _check_c5, _check_c6,
    _check_c7, _check_c8, _check_c9, _check_c10,
)


# ---------------------------------------------------------------------------
# 入口
# ---------------------------------------------------------------------------


def run_consistency_checks(conn) -> dict:
    """跑 C1–C10 全套（只读），返回报告 dict。

    结构：``{"checks": [{id,name,status,reason,details}...],
    "summary": {"pass","fail","skip","checked_at_ms"}}``。
    单条检查内部抛错时按 FAIL 如实上报（含异常名），绝不吞错变绿。
    """
    checks: list[dict] = []
    for check in _CHECKS:
        try:
            checks.append(check(conn))
        except Exception as exc:  # noqa: BLE001 - 校验器自身出错必须可见
            checks.append(_result(
                check.__name__.rsplit("_", 1)[-1].upper(), _STATUS_FAIL,
                f"校验器异常：{type(exc).__name__}: {exc}",
            ))
    summary = {
        "pass": sum(1 for c in checks if c["status"] == _STATUS_PASS),
        "fail": sum(1 for c in checks if c["status"] == _STATUS_FAIL),
        "skip": sum(1 for c in checks if c["status"] == _STATUS_SKIP),
        "checked_at_ms": _now_ms(),
    }
    return {"checks": checks, "summary": summary}


def format_report(report: dict) -> str:
    """报告式输出：每条 C1–C10 一行 ``Cn STATUS 名称 —— 原因``。"""
    lines = []
    for check in report["checks"]:
        details = check.get("details") or {}
        extra = ""
        if details:
            try:
                extra = " " + json.dumps(details, ensure_ascii=False, sort_keys=True)
            except (TypeError, ValueError):
                extra = ""
        lines.append(
            f"{check['id']} {check['status']} {check['name']} —— {check['reason']}{extra}"
        )
    summary = report["summary"]
    lines.append(
        f"汇总: PASS={summary['pass']} FAIL={summary['fail']} SKIP={summary['skip']}"
        f" checked_at_ms={summary['checked_at_ms']}"
    )
    return "\n".join(lines)
