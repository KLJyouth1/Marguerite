#!/usr/bin/env python3
"""多租户 DDL 可执行验收（可回归，非临时命令）。

**校验对象是真实迁移目录**：`server/app/multitenant/migrations/`（当前 `001_init.sql`），
经真实迁移器 `app.multitenant.db.Database.migrate()` 在临时 SQLite 上执行 —— 与线上
同一份 DDL、同一段 append-only 触发器安装逻辑（`db.APPEND_ONLY_TABLES`），不是从
`docs/design/` 抄一份设计稿来验。

逐条断言硬约束**真的会拒绝**非法写入：
  - I1：Provisioning 被标记 reused、部署冒烟失败 -> 拒绝
  - I2：伪造 VerifiedReuse（质量下降 / 部署未执行 / 冒烟失败 / 规则裁判 / 无节省
        / 未标定 / 无基线 ID / 低于质量下界）-> 拒绝
  - I3：验证实耗超预算、验证预算超过节省额 -> 拒绝
  - I4：合成数据标定 / 样本不足 / 无报告 / 确定性规则裁判 / Actor 自评 -> 拒绝
  - append-only：账本、回执、标定基线的 UPDATE / DELETE -> 拒绝（触发器由 db.py 安装）
  - 对账视图：`mt_metering_report` 存在且可查询

真实迁移没有多租户 DDL 时，本脚本报「无实物可校验」并非 0 退出，绝不从设计稿造一份。
"""

from __future__ import annotations

import shutil
import sqlite3
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
SERVER = ROOT / "server"
MIGRATIONS = SERVER / "app" / "multitenant" / "migrations"

sys.path.insert(0, str(SERVER))

RECEIPT_COLS = (
    "receipt_id, org_id, node_id, guard_version, tool_versions_hash, model_version, "
    "actor_q_bp, reuse_q_bp, delta_q_bp, saved_tokens, verification_budget, "
    "verifier_kind, verifier_conf_bp, deployment_executed, deployment_smoke_passed, "
    "verdict, quality_floor_bp, baseline_receipt_id, calibration_state, recorded_at_ms"
)
RECEIPT_SQL = (
    f"INSERT INTO mtq_quality_receipts({RECEIPT_COLS}) "
    f"VALUES({','.join(['?'] * len(RECEIPT_COLS.split(',')))})"
)

BASELINE_COLS = (
    "baseline_receipt_id, org_id, quality_floor_bp, actor_q_bp, sample_count, "
    "calibration_state, provenance, baseline_produced_by, guard_version, "
    "tool_versions_hash, model_version, verifier_kind, measured_at_ms, report_ref"
)
BASELINE_SQL = (
    f"INSERT INTO mtq_calibration_baselines({BASELINE_COLS}) "
    f"VALUES({','.join(['?'] * len(BASELINE_COLS.split(',')))})"
)

LEDGER_COLS = (
    "quality_budget_entry_id, org_id, quality_period_key, actor_tokens_budget, "
    "actor_tokens_used, saved_tokens, verification_budget, verification_spent, recorded_at_ms"
)
LEDGER_SQL = (
    f"INSERT INTO mtq_quality_budget_ledger({LEDGER_COLS}) "
    f"VALUES({','.join(['?'] * len(LEDGER_COLS.split(',')))})"
)

ACTION_SQL = (
    "INSERT INTO mtq_deployment_actions("
    "action_id, org_id, task_id, side_effect_class, executed, reused, smoke_passed, executed_at_ms"
    ") VALUES(?,?,?,?,?,?,?,?)"
)

# 列顺序索引（改动 DDL 列顺序时必须同步改这里，否则非法用例会错位）。
RECEIPT_INDEX = {
    "actor_q_bp": 6,
    "reuse_q_bp": 7,
    "delta_q_bp": 8,
    "saved_tokens": 9,
    "verification_budget": 10,
    "verifier_kind": 11,
    "deployment_executed": 13,
    "deployment_smoke_passed": 14,
    "verdict": 15,
    "quality_floor_bp": 16,
    "baseline_receipt_id": 17,
    "calibration_state": 18,
}
BASELINE_INDEX = {
    "sample_count": 4,
    "calibration_state": 5,
    "provenance": 6,
    "baseline_produced_by": 7,
    "verifier_kind": 11,
    "report_ref": 13,
}


def legal_receipt() -> tuple:
    return (
        "r1", "o1", "n1", "g1", "t4", "m7",
        8000, 8250, 250, 1800, 540,
        "IndependentModel", 9500, 1, 1, "VerifiedReuse",
        8000, "b1", "Calibrated", 1,
    )


def legal_baseline() -> tuple:
    return (
        "b1", "o1", 8000, 8000, 40, "Calibrated", "measured",
        "IndependentVerifier", "g1", "t4", "m7", "IndependentModel", 1,
        "artifacts/calibration/2026-11-06-measured.json",
    )


def receipt_with(**changes) -> tuple:
    row = list(legal_receipt())
    for key, value in changes.items():
        row[RECEIPT_INDEX[key]] = value
    return tuple(row)


def baseline_with(**changes) -> tuple:
    row = list(legal_baseline())
    for key, value in changes.items():
        row[BASELINE_INDEX[key]] = value
    return tuple(row)


def main() -> int:
    # Windows 控制台默认 cp936：不重配就按 GBK 落盘，中文失败原因会变乱码
    # （AGENTS.md §8 已把这条列成门禁脚本硬要求）。
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    if not MIGRATIONS.is_dir():
        print("SCANNED=0")
        print(f"[FAIL] 真实迁移目录不存在: {MIGRATIONS}")
        return 1
    ddl_files = sorted(MIGRATIONS.glob("*.sql"))
    if not ddl_files:
        # 无实物可校验：如实报，不拿设计稿凑数。
        print("SCANNED=0")
        print(f"[FAIL] 真实迁移目录里没有 *.sql（该检查当前无实物可校验）: {MIGRATIONS}")
        return 1

    try:
        from app.multitenant.db import APPEND_ONLY_TABLES, Database
    except Exception as exc:  # noqa: BLE001 -- 导入失败就是检查失效，不是通过
        print(f"[FAIL] 无法导入真实迁移器 app.multitenant.db: {exc}")
        return 1

    print(f"迁移源: {', '.join(str(p.relative_to(ROOT)) for p in ddl_files)}")

    # 真实路径：临时库 + 真实 migrate()（含 db.py 安装的 append-only 触发器）。
    tmp = tempfile.mkdtemp(prefix="mtq-ddl-")
    db_path = Path(tmp) / "mt.db"
    database = Database(f"sqlite:///{db_path.as_posix()}")
    database.migrate()
    database.close()
    con = sqlite3.connect(db_path)

    passed = 0
    failed: list[str] = []

    def ok(name: str, cond: bool, detail: str = "") -> None:
        nonlocal passed
        if cond:
            passed += 1
            print(f"[PASS] {name} {detail}")
        else:
            failed.append(name)
            print(f"[FAIL] {name} {detail}")

    def rejects(name: str, sql: str, row: tuple) -> None:
        """非法写入必须被 IntegrityError 拒；成功即判红（不是「跳过」）。"""
        try:
            con.execute(sql, row)
            ok(name, False, "非法写入竟然成功了")
        except sqlite3.IntegrityError:
            ok(name, True)

    tables = {r[0] for r in con.execute(
        "SELECT name FROM sqlite_master WHERE type='table'").fetchall()}
    views = {r[0] for r in con.execute(
        "SELECT name FROM sqlite_master WHERE type='view'").fetchall()}
    expected = {
        "mt_orgs", "mt_users", "mt_memberships", "mt_quota_ledger",
        "mtq_deployment_actions", "mtq_quality_receipts", "mtq_reuse_audit",
        "mtq_calibration_baselines", "mtq_quality_budget_ledger",
    }
    ok("真实迁移建表", expected <= tables, f"{len(tables & expected)}/{len(expected)} 张关键表")
    ok("对账视图存在", "mt_metering_report" in views, sorted(views)[:3].__str__())

    # 2026-12-04：015_org_kind 给 mt_orgs 加了 org_kind（有默认值），裸 VALUES
    # 再次因列数不符而崩。与 mt_users 一样改成显式列名，后续加列不再误伤本校验。
    con.execute(
        "INSERT INTO mt_orgs(id, name, status, created_at_ms, updated_at_ms)"
        " VALUES(?,?,?,?,?)",
        ("o1", "星野工作室", "active", 1, 1),
    )
    # 2026-11-16：004_user_profile 给 mt_users 加了 display_name/avatar（均有默认值），
    # 裸 VALUES 插入因列数不符而崩。改成显式列名，后续再加列不会再误伤本校验。
    con.execute(
        "INSERT INTO mt_users"
        "(id, email, password_hash, email_verified_at_ms, status, created_at_ms, updated_at_ms)"
        " VALUES(?,?,?,?,?,?,?)",
        ("u1", "demo@example.invalid", "x", 1, "active", 1, 1),
    )
    con.execute(BASELINE_SQL, legal_baseline())
    ok("种子数据写入", True, "org / user / calibration_baseline")

    # ── I4：基线自身的硬约束 ──────────────────────────────────────────────
    bad_baselines = [
        ("I4 拒绝：合成数据标定", baseline_with(provenance="synthetic")),
        ("I4 拒绝：样本数不足", baseline_with(sample_count=5)),
        ("I4 拒绝：无标定报告", baseline_with(report_ref="")),
        ("I4 拒绝：确定性规则裁判", baseline_with(verifier_kind="DeterministicRule")),
        ("I4 拒绝：Actor 自评基线", baseline_with(baseline_produced_by="ActorSelf")),
    ]
    for name, row in bad_baselines:
        rejects(name, BASELINE_SQL, ("bad_" + row[0],) + row[1:])

    # ── 合法 VerifiedReuse ────────────────────────────────────────────────
    con.execute(RECEIPT_SQL, legal_receipt())
    ok("合法 VerifiedReuse 可写入", True,
       "delta_q=250bp / 部署真 / 冒烟真 / 独立裁判 / 已标定基线 b1")

    # ── I2：伪造凭证必须被拒 ──────────────────────────────────────────────
    bad_receipts = [
        ("质量下降", receipt_with(reuse_q_bp=7999, delta_q_bp=-1)),
        ("delta 与分量不一致", receipt_with(delta_q_bp=999)),
        ("部署未执行", receipt_with(deployment_executed=0)),
        ("冒烟失败", receipt_with(deployment_smoke_passed=0)),
        ("确定性规则裁判", receipt_with(verifier_kind="DeterministicRule")),
        ("无 token 节省", receipt_with(saved_tokens=0, verification_budget=0)),
    ]
    for name, base in bad_receipts:
        rejects(f"I2 拒绝：{name}", RECEIPT_SQL,
                (name.replace(" ", "_") + "_rid",) + base[1:])

    # ── I4：未标定 / 无基线 / 低于下界均不得签发 VerifiedReuse ──────────────
    bad_i4 = [
        ("未标定却签发", receipt_with(calibration_state="Uncalibrated")),
        ("无基线回执 ID", receipt_with(baseline_receipt_id="")),
        ("观测质量低于下界",
         receipt_with(actor_q_bp=7000, reuse_q_bp=7900, delta_q_bp=900,
                      quality_floor_bp=8000)),
    ]
    for name, base in bad_i4:
        rejects(f"I4 拒绝：{name}", RECEIPT_SQL,
                (name.replace(" ", "_") + "_rid",) + base[1:])

    # RejectToActor 的低质量凭证合法（拒绝路径也要能留证，且未标定亦可）
    con.execute(RECEIPT_SQL,
                ("r_reject", "o1", "n2", "g1", "t4", "m7",
                 8000, 7999, -1, 100000, 30000, "IndependentModel", 9600,
                 1, 1, "RejectToActor", 0, "", "Uncalibrated", 2))
    ok("拒绝路径可留证", True, "RejectToActor 不受 VerifiedReuse 四要件与 I4 限制")

    # ── I1：部署动作 ──────────────────────────────────────────────────────
    con.execute(ACTION_SQL, ("a1", "o1", "task1", "Provisioning", 1, 0, 1, 1))
    ok("I1 合法：部署真实执行且冒烟通过", True)
    for name, row in [
        ("部署被标记复用", ("a2", "o1", "task1", "Provisioning", 1, 1, 1, 1)),
        ("部署冒烟失败", ("a3", "o1", "task1", "Provisioning", 1, 0, 0, 1)),
    ]:
        rejects(f"I1 拒绝：{name}", ACTION_SQL, row)

    # ── I3：双账本 ────────────────────────────────────────────────────────
    con.execute(LEDGER_SQL,
                ("q1", "o1", "2026-11", 10000, 4000, 1800, 540, 400, 1))
    ok("I3 合法：验证实耗在预算内", True)
    for name, row in [
        ("验证实耗超预算", ("q2", "o1", "2026-11", 10000, 4000, 1800, 540, 600, 2)),
        ("验证预算超过节省额", ("q3", "o1", "2026-11", 10000, 4000, 1800, 2000, 400, 3)),
    ]:
        rejects(f"I3 拒绝：{name}", LEDGER_SQL, row)

    # ── append-only 触发器（由真实迁移器 db.py 安装） ─────────────────────
    append_only = [t for t in (
        "mtq_quality_receipts", "mtq_calibration_baselines", "mtq_quality_budget_ledger",
    ) if t in APPEND_ONLY_TABLES]
    ok("append-only 覆盖质量三表", len(append_only) == 3, ",".join(append_only))
    for name, sql in [
        ("账本 UPDATE", "UPDATE mtq_quality_budget_ledger SET saved_tokens=0 WHERE quality_budget_entry_id='q1'"),
        ("账本 DELETE", "DELETE FROM mtq_quality_budget_ledger WHERE quality_budget_entry_id='q1'"),
        ("回执 UPDATE", "UPDATE mtq_quality_receipts SET delta_q_bp=-1 WHERE receipt_id='r1'"),
        ("回执 DELETE", "DELETE FROM mtq_quality_receipts WHERE receipt_id='r1'"),
        ("基线 UPDATE", "UPDATE mtq_calibration_baselines SET quality_floor_bp=0 WHERE baseline_receipt_id='b1'"),
        ("基线 DELETE", "DELETE FROM mtq_calibration_baselines WHERE baseline_receipt_id='b1'"),
    ]:
        try:
            con.execute(sql)
            ok(f"append-only 拒绝：{name}", False, "篡改竟然成功了")
        except sqlite3.IntegrityError:
            ok(f"append-only 拒绝：{name}", True)

    # ── 对账视图可查询 ────────────────────────────────────────────────────
    con.execute(
        "INSERT INTO mt_metering_ledger(id, org_id, unit, period_start_ms, state, "
        "traffic_class, source_id, usage_amount, saved_amount, "
        "host_known_model_tool_rounds, created_at_ms) "
        "VALUES('m1','o1','token',1,'METERED','production','s1',10,5,1,1)"
    )
    report = con.execute("SELECT COUNT(*) FROM mt_metering_report").fetchone()
    ok("mt_metering_report 可查询", report is not None, f"rows={report[0] if report else '?'}")

    total = passed + len(failed)
    print(f"SCANNED={len(ddl_files)}")
    print(f"=== {'PASS' if not failed else 'FAIL'}: {passed}/{total} 项 DDL 验收通过 ===")
    if failed:
        print("失败项: " + ", ".join(failed))
    con.close()
    shutil.rmtree(tmp, ignore_errors=True)
    return 0 if not failed else 1


if __name__ == "__main__":
    sys.exit(main())
