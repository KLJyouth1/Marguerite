"""自检扩展：超脑 Phase 1 的新增检查项（供 guardian/selfcheck.py §16 调用）。

用法（见 INTEGRATION.md）：selfcheck.py main() 末尾、汇总打印之前加
§16 一节，import 本模块并逐项跑 ``superbrain_checks()``。

全部是纯逻辑检查：不发网络、不读真实密钥、不碰计费与账本、不写
业务数据。清单生成/比对只在 tempfile 临时目录里做。
"""

from __future__ import annotations

import os
import tempfile
from pathlib import Path
from typing import Callable

try:
    from . import agents_wiring, diagnose, integrity, maintenance, watchdog
except ImportError:  # 直接以脚本跑（python3 selfcheck_ext.py）时相对导入无父包
    import sys as _sys
    from pathlib import Path as _Path
    _sys.path.insert(0, str(_Path(__file__).resolve().parents[1]))
    from superbrain import agents_wiring, diagnose, integrity, maintenance, watchdog  # noqa: E402


def _check_watchdog_classify() -> bool:
    return (
        watchdog.classify_http(status_code=200, latency_ms=100, error=None) == watchdog.OK
        and watchdog.classify_http(status_code=200, latency_ms=6000, error=None) == watchdog.DEGRADED
        and watchdog.classify_http(status_code=404, latency_ms=100, error=None) == watchdog.DEGRADED
        and watchdog.classify_http(status_code=500, latency_ms=100, error=None) == watchdog.DOWN
        and watchdog.classify_http(status_code=None, latency_ms=None,
                                   error="ConnectionRefused") == watchdog.DOWN
        and watchdog.classify_disk(50.0) == watchdog.OK
        and watchdog.classify_disk(85.0) == watchdog.DEGRADED
        and watchdog.classify_disk(96.0) == watchdog.DOWN
        and watchdog.classify_cert(40.0) == watchdog.OK
        and watchdog.classify_cert(20.0) == watchdog.DEGRADED
        and watchdog.classify_cert(3.0) == watchdog.DOWN
        and watchdog.classify_cert(None) == watchdog.DEGRADED
        and watchdog.classify_systemd("active") == watchdog.OK
        and watchdog.classify_systemd("failed") == watchdog.DOWN
        and watchdog.classify_systemd("inactive") == watchdog.DEGRADED
        and watchdog.overall_status([]) == watchdog.DEGRADED  # 没跑过不谎报 OK
    )


def _check_watchdog_timeline() -> bool:
    timeline = watchdog.HealthTimeline()
    if timeline.summary()["status"] != "未接通":
        return False
    results = [watchdog.ProbeResult(name="api_health", status=watchdog.OK),
               watchdog.ProbeResult(name="disk", status=watchdog.DEGRADED)]
    timeline.record(results)
    summary = timeline.summary()
    return (summary["status"] == "已接通" and summary["overall"] == watchdog.DEGRADED
            and summary["degraded"] == ["disk"] and summary["down"] == [])


def _check_watchdog_run_once_isolated() -> bool:
    """单轮调度：探针抛错只记该探针 DOWN，不拖垮整轮；非法状态也判 DOWN。"""
    def _boom() -> watchdog.ProbeResult:
        raise RuntimeError("boom")

    def _bad() -> watchdog.ProbeResult:
        return watchdog.ProbeResult(name="bad", status="???")

    wd = watchdog.Watchdog({
        "ok": lambda: watchdog.ProbeResult(name="ok", status=watchdog.OK),
        "boom": _boom,
        "bad": _bad,
    })
    results = wd.run_once()
    by_name = {r.name: r.status for r in results}
    return (by_name == {"ok": watchdog.OK, "boom": watchdog.DOWN, "bad": watchdog.DOWN}
            and wd.timeline.latest() is not None)


def _check_watchdog_vault_honest() -> bool:
    """密钥库探针只判配没配：环境变量缺失时 DEGRADED，且不返回任何密钥内容。"""
    old = os.environ.pop("GW_SECRET_KEY", None)
    try:
        result = watchdog.probe_vault()
        if result.status != watchdog.DEGRADED:
            return False
        blob = str(result.to_dict())
        return "GW_SECRET_KEY" not in blob or old is None or old not in blob
    finally:
        if old is not None:
            os.environ["GW_SECRET_KEY"] = old


def _check_diagnose_gw_secret() -> bool:
    d = diagnose.diagnose(
        error_text="保存失败 500",
        code="GW_SECRET_KEY_MISSING",
        log_lines=["2026-12-08 ERROR GW_SECRET_KEY_MISSING seal() 抛 500"],
        trace_id="trace-001")
    return (d.rule is not None and d.rule.fingerprint == "GW_SECRET_KEY_MISSING"
            and d.confidence == "high" and "trace-001" in str(d.evidence)
            and len(d.verify_steps) >= 1)


def _check_diagnose_unconfirmed() -> bool:
    """无规则指纹、无证据 → 必须标“未确诊”，不猜原因。"""
    d = diagnose.diagnose(error_text="某个没见过的错误", code="UNKNOWN_XYZ")
    return d.verdict == diagnose.UNCONFIRMED and d.rule is None


def _check_diagnose_probe_ok() -> bool:
    d = diagnose.diagnose_from_probe(
        watchdog.ProbeResult(name="api_health", status=watchdog.OK))
    return d.verdict == "无异常，无须诊断"


def _check_maintenance_rotation_plan() -> bool:
    actions = maintenance.plan_rotation([
        {"path": "app.log", "size_bytes": 50_000_000, "index": 0},
        {"path": "app.log.1", "size_bytes": 40_000_000, "index": 1},
        {"path": "app.log.6", "size_bytes": 10_000_000, "index": 6},
    ], max_bytes=10_000_000, keep=5)
    by_path = {a.path: a.action for a in actions}
    return by_path == {"app.log": "rotate", "app.log.1": "compress",
                       "app.log.6": "skip"}


def _check_maintenance_rotation_real() -> bool:
    """真实轮转（tempfile 内）：当前日志轮转为 .1.gz，产生新空日志。"""
    with tempfile.TemporaryDirectory() as tmp:
        log = Path(tmp) / "app.log"
        log.write_text("x" * 100, encoding="utf-8")
        result = maintenance.rotate_log(log, keep=3)
        return (result["rotated"] is True
                and Path(str(log) + ".1.gz").is_file()
                and log.is_file() and log.stat().st_size == 0)


def _check_maintenance_cleanup_gate() -> bool:
    """清理审批门：无批准 → 拒绝；白名单外目录 → 拒绝；白名单内 +
    Noah 批准 → 只删计划内候选。"""
    with tempfile.TemporaryDirectory() as tmp:
        allowed_dir = Path(tmp) / "tmpdir"
        allowed_dir.mkdir()
        old = allowed_dir / "old.tmp"
        old.write_text("x", encoding="utf-8")
        os.utime(old, (1_000_000_000, 1_000_000_000))
        allowed = (str(allowed_dir),)
        plan = maintenance.plan_cleanup(allowed_dir, older_than_days=7.0,
                                        allowed=allowed)
        if len(plan.candidates) != 1:
            return False
        try:
            maintenance.execute_cleanup(plan, approved_by="")
            return False
        except maintenance.ApprovalRequired:
            pass
        try:
            maintenance.plan_cleanup("/etc", allowed=allowed)
            return False
        except maintenance.UnsafePath:
            pass
        result = maintenance.execute_cleanup(plan, approved_by="noah", allowed=allowed)
        return result["deleted"] == [str(old)] and not old.exists()


def _check_maintenance_cert_tiers() -> bool:
    return (maintenance.cert_alert_level(40.0) is None
            and maintenance.cert_alert_level(30.0) == 30
            and maintenance.cert_alert_level(14.0) == 14
            and maintenance.cert_alert_level(7.0) == 7
            and maintenance.cert_alert_level(3.0) == 7
            and maintenance.disk_alert(50.0) is None
            and maintenance.disk_alert(85.0)["level"] == "warning"
            and maintenance.disk_alert(96.0)["level"] == "critical")


def _check_maintenance_backup_reuse() -> bool:
    """备份口径复用 security_ops：本地无 guardian 时诚实标 fallback，
    不伪装已接通；有 guardian 时口径须为 3-2-1-1-0。"""
    summary = maintenance.backup_policy_summary()
    if summary["source"].startswith("guardian.security_ops"):
        return (summary["copies"] == 3 and summary["max_errors"] == 0
                and "审计日志" in summary["rto_rpo"])
    return summary["source"].startswith("fallback") and summary["copies"] == 3


def _check_maintenance_restore_drill() -> bool:
    ok = maintenance.record_backup_drill(kind="monthly", target="审计日志",
                                         errors=0, detail="例行")
    bad = maintenance.record_backup_drill(kind="monthly", target="审计日志",
                                          errors=2, detail="抽样失败")
    try:
        maintenance.record_backup_drill(kind="weekly", target="审计日志", errors=0)
        return False
    except ValueError:
        pass
    return ok["passed"] is True and bad["passed"] is False


def _check_maintenance_advisory_no_upgrade() -> bool:
    """依赖公告只提醒：输出里只有提醒动作，没有任何升级/安装动作。"""
    out = maintenance.check_advisories([
        maintenance.Advisory(package="pkg-a", severity="critical",
                             summary="RCE", fixed_version="2.0.1"),
        maintenance.Advisory(package="pkg-b", severity="low", summary="info"),
    ])
    return (len(out) == 2 and out[0]["package"] == "pkg-a"
            and all("不自动升级" in r["action"] for r in out))


def _check_integrity_manifest_roundtrip() -> bool:
    """清单生成→改文件→比对：改过的文件进 modified，.env/日志/数据库
    不进清单；无清单时 verify_deployment 报“未接通”。"""
    with tempfile.TemporaryDirectory() as tmp:
        root = Path(tmp)
        (root / "website").mkdir()
        (root / "server" / "app").mkdir(parents=True)
        good = root / "website" / "index.html"
        good.write_text("<html/>", encoding="utf-8")
        (root / "server" / "app" / "main.py").write_text("x=1\n", encoding="utf-8")
        (root / "server" / ".env").write_text("SECRET=xxx\n", encoding="utf-8")
        (root / "server" / "app.log").write_text("log\n", encoding="utf-8")
        (root / "server" / "app.db").write_text("db\n", encoding="utf-8")
        manifest = integrity.build_manifest(root, commit_sha="abc123")
        if ".env" in str(manifest["files"]) or "app.log" in str(manifest["files"]):
            return False
        if set(manifest["files"]) != {"website/index.html", "server/app/main.py"}:
            return False
        manifest_path = root / "manifest.json"
        integrity.write_manifest(manifest, manifest_path)
        if integrity.verify_deployment(root, root / "no-such.json")["status"] != "未接通":
            return False
        good.write_text("<html>changed</html>", encoding="utf-8")
        result = integrity.verify_deployment(root, manifest_path)
        return (result["status"] == "已接通" and result["clean"] is False
                and result["modified"] == ["website/index.html"])


def _check_integrity_version_unknown() -> bool:
    """没有 SHA 就写 unknown，不编造。"""
    for key in ("MARGUERITE_COMMIT_SHA", "GIT_COMMIT_SHA", "MARGUERITE_BUILD_TIME",
                "MARGUERITE_VERSION"):
        os.environ.pop(key, None)
    info = integrity.version_info(root="/nonexistent-root")
    return info["commit_sha"] == "unknown" and info["build_time"] is None


def _check_agents_platform_honest() -> bool:
    """平台运维接线：没跑过探针 → 未接通；跑过且全 OK → 已接通；
    其余子智能体（含安全守护）继续未接通。"""
    if agents_wiring.platform_ops_status(None)["status"] != "未接通":
        return False
    timeline = watchdog.HealthTimeline()
    timeline.record([watchdog.ProbeResult(name="api_health", status=watchdog.OK)])
    store = {"timeline": timeline}
    live = agents_wiring.platform_ops_status(store)
    if live["status"] != "已接通":
        return False
    roster = agents_wiring.roster_with_live_status(store)
    by_id = {r["id"]: r["status"] for r in roster}
    return (by_id.get("agent-platform") == "已接通"
            and by_id.get("agent-security") == "未接通"
            and len(roster) == 9)


def _check_router_imports_only_own_lane() -> bool:
    """路由模块只 import 本包与仓库既有模块（auth/errors），
    不 import 其他并行路的模块。读源码文本判定，不 import router
    （自检环境不一定装 FastAPI；仓库里以源码为准同样成立）。"""
    from pathlib import Path
    src = (Path(__file__).resolve().parent / "router.py").read_text(encoding="utf-8")
    forbidden = ("defense", "tracing", "incident", "alerting", "extension")
    if any(f"superbrain.{name}" in src or f"from .{name} import" in src
           for name in forbidden):
        return False
    return ("APIRouter" in src and "/api/superbrain" in src
            and "/api/version" in src)


def superbrain_checks() -> list[tuple[str, Callable[[], bool]]]:
    """(检查名, 检查函数) 列表：命名 sb1–sb18，对应 selfcheck.py §16。"""
    return [
        ("sb1-watchdog-classify", _check_watchdog_classify),
        ("sb2-watchdog-timeline", _check_watchdog_timeline),
        ("sb3-watchdog-run-once-isolated", _check_watchdog_run_once_isolated),
        ("sb4-watchdog-vault-honest", _check_watchdog_vault_honest),
        ("sb5-diagnose-gw-secret", _check_diagnose_gw_secret),
        ("sb6-diagnose-unconfirmed", _check_diagnose_unconfirmed),
        ("sb7-diagnose-probe-ok", _check_diagnose_probe_ok),
        ("sb8-maintenance-rotation-plan", _check_maintenance_rotation_plan),
        ("sb9-maintenance-rotation-real", _check_maintenance_rotation_real),
        ("sb10-maintenance-cleanup-gate", _check_maintenance_cleanup_gate),
        ("sb11-maintenance-cert-disk-tiers", _check_maintenance_cert_tiers),
        ("sb12-maintenance-backup-reuse", _check_maintenance_backup_reuse),
        ("sb13-maintenance-restore-drill", _check_maintenance_restore_drill),
        ("sb14-maintenance-advisory-no-upgrade", _check_maintenance_advisory_no_upgrade),
        ("sb15-integrity-manifest-roundtrip", _check_integrity_manifest_roundtrip),
        ("sb16-integrity-version-unknown", _check_integrity_version_unknown),
        ("sb17-agents-platform-honest", _check_agents_platform_honest),
        ("sb18-router-imports-only-own-lane", _check_router_imports_only_own_lane),
    ]


def run_superbrain_checks() -> tuple[list[str], list[str]]:
    """独立跑全部检查（不依赖 selfcheck.py）：返回 (通过名, 失败名)。"""
    passes: list[str] = []
    failures: list[str] = []
    for name, fn in superbrain_checks():
        try:
            (passes if fn() else failures).append(name)
        except Exception as exc:  # noqa: BLE001 - 检查本身抛错即失败项
            failures.append(f"{name}（{type(exc).__name__}：{exc}）")
    return passes, failures


if __name__ == "__main__":
    passed, failed = run_superbrain_checks()
    print(f"超脑自检：通过 {len(passed)} 项，失败 {len(failed)} 项")
    for item in failed:
        print(f"  FAIL {item}")
    raise SystemExit(1 if failed else 0)
