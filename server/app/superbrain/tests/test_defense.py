"""超脑 A4 防御器隔离桩测试（纯逻辑，不碰网络、不读真实凭据）。

跑法（在 staging 根目录）：
    python3 -m unittest discover -s server/app/superbrain/tests -v

覆盖：账号锁定状态机（含指数退避）、IP 递进封禁、TTL 到期自动解封、
回环/内网/链路本地排除出风险榜、令牌桶限流（含攻击收紧）、信誉分衰减、
审计回调、SocLite 升档审批、agent-security 接真实数据。
时间全部用假时钟推进（DefenseEngine 的 now 参数注入）。
"""

from __future__ import annotations

import importlib.util
import sys
import types
import unittest
from datetime import datetime, timedelta, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
DEFENSE_PATH = HERE.parent / "defense.py"
SECURITY_OPS_PATH = HERE.parent.parent / "guardian" / "security_ops.py"
AGENTS_PATH = HERE.parent.parent / "guardian" / "agents.py"


def _load_standalone(name: str, path: Path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


def _load_security_ops():
    """security_ops.py 用相对导入（.audit / .tools），用桩模块喂给它。"""
    pkg = types.ModuleType("gpkg")
    pkg.__path__ = []
    sys.modules["gpkg"] = pkg

    audit_stub = types.ModuleType("gpkg.audit")

    class AuditLog:  # 只给类型引用用，测试不实例化
        pass

    audit_stub.AuditLog = AuditLog
    sys.modules["gpkg.audit"] = audit_stub

    tools_stub = types.ModuleType("gpkg.tools")

    class SkillRecord:
        pass

    def check_promotion_thresholds(skill):
        class R:
            passed = False
            reasons = []
        return R()

    tools_stub.SkillRecord = SkillRecord
    tools_stub.check_promotion_thresholds = check_promotion_thresholds
    sys.modules["gpkg.tools"] = tools_stub

    spec = importlib.util.spec_from_file_location("gpkg.security_ops",
                                                  SECURITY_OPS_PATH)
    module = importlib.util.module_from_spec(spec)
    sys.modules["gpkg.security_ops"] = module
    spec.loader.exec_module(module)
    return module


defense = _load_standalone("defense_under_test", DEFENSE_PATH)
security_ops = _load_security_ops()
agents_mod = _load_standalone("agents_under_test", AGENTS_PATH)

DefenseEngine = defense.DefenseEngine
DefenseConfig = defense.DefenseConfig
is_internal_ip = defense.is_internal_ip

T0 = datetime(2026, 12, 8, 12, 0, 0, tzinfo=timezone.utc)


def minutes(n: int) -> timedelta:
    return timedelta(minutes=n)


def hours(n: float) -> timedelta:
    return timedelta(hours=n)


class DefenseEngineTest(unittest.TestCase):
    def setUp(self):
        self.audit_events: list[dict] = []
        self.engine = DefenseEngine(audit_sink=self.audit_events.append)

    def _fail(self, ip: str, account: str, at: datetime, count: int = 1):
        result = {}
        for _ in range(count):
            result = self.engine.record_login_failure(ip=ip, account=account, now=at)
        return result

    # -- 账号锁定 -----------------------------------------------------------
    def test_account_locks_after_5_failures_in_10_minutes(self):
        self._fail("203.0.113.5", "alice", T0, 5)
        self.assertTrue(self.engine.is_account_locked("alice", now=T0))
        self.assertTrue(any(e["action"] == "account_lock"
                            for e in self.audit_events))

    def test_account_not_locked_below_threshold(self):
        self._fail("203.0.113.5", "alice", T0, 4)
        self.assertFalse(self.engine.is_account_locked("alice", now=T0))

    def test_account_lock_expires_after_30_minutes(self):
        self._fail("203.0.113.5", "alice", T0, 5)
        self.assertTrue(self.engine.is_account_locked("alice", now=T0 + minutes(29)))
        self.assertFalse(self.engine.is_account_locked("alice", now=T0 + minutes(30)))
        self.assertTrue(any(e["action"] == "account_unlock_expired"
                            for e in self.audit_events))

    def test_account_lock_backoff_doubles_within_24h(self):
        self._fail("203.0.113.5", "alice", T0, 5)  # 锁 30 分钟
        t1 = T0 + minutes(31)
        self._fail("203.0.113.5", "alice", t1, 5)  # 24 小时内再犯
        self.assertTrue(self.engine.is_account_locked("alice", now=t1 + minutes(59)))
        self.assertFalse(self.engine.is_account_locked("alice", now=t1 + minutes(60)))

    def test_success_resets_failure_count(self):
        self._fail("203.0.113.5", "alice", T0, 4)
        self.engine.record_login_success(ip="203.0.113.5", account="alice", now=T0)
        self._fail("203.0.113.5", "alice", T0 + minutes(1), 4)
        self.assertFalse(self.engine.is_account_locked("alice", now=T0 + minutes(1)))

    # -- IP 封禁（递进） -----------------------------------------------------
    def test_ip_banned_after_10_failures_for_1_hour(self):
        result = self._fail("203.0.113.9", "u1", T0, 10)
        self.assertTrue(result["ip_banned"])
        self.assertEqual(result["ban"].level, 1)
        self.assertTrue(self.engine.is_ip_blocked("203.0.113.9", now=T0))
        self.assertTrue(self.engine.is_ip_blocked("203.0.113.9", now=T0 + minutes(59)))
        self.assertFalse(self.engine.is_ip_blocked("203.0.113.9", now=T0 + hours(1)))

    def test_ip_repeat_offense_within_24h_banned_24_hours(self):
        self._fail("203.0.113.9", "u1", T0, 10)  # 首犯 1 小时
        t1 = T0 + hours(1, ) + minutes(1)
        result = self._fail("203.0.113.9", "u1", t1, 10)  # 24 小时内再犯
        self.assertEqual(result["ban"].level, 2)
        self.assertTrue(self.engine.is_ip_blocked("203.0.113.9", now=t1 + hours(23)))
        self.assertFalse(self.engine.is_ip_blocked("203.0.113.9", now=t1 + hours(24)))

    def test_ip_third_offense_within_7_days_banned_7_days_and_review(self):
        self._fail("203.0.113.9", "u1", T0, 10)  # 第 1 次
        t1 = T0 + hours(2)
        self._fail("203.0.113.9", "u1", t1, 10)  # 第 2 次（24 小时内）
        t2 = t1 + hours(25)
        result = self._fail("203.0.113.9", "u1", t2, 10)  # 7 天内第 3 次
        self.assertEqual(result["ban"].level, 3)
        self.assertTrue(result["ban"].needs_manual_review)
        self.assertTrue(self.engine.is_ip_blocked("203.0.113.9", now=t2 + timedelta(days=6)))
        self.assertFalse(self.engine.is_ip_blocked("203.0.113.9",
                                                   now=t2 + timedelta(days=7)))

    def test_purge_expired_unbans_and_unlocks(self):
        self._fail("203.0.113.9", "u1", T0, 10)
        self._fail("203.0.113.10", "bob", T0, 5)
        out = self.engine.purge_expired(now=T0 + hours(2))
        self.assertEqual(out["unbanned_ips"], ["203.0.113.9"])
        # 注意：u1 在 10 次失败里第 5 次就触发了账号锁定，所以一并到期解锁。
        self.assertEqual(out["unlocked_accounts"], ["u1", "bob"])
        self.assertFalse(self.engine.is_ip_blocked("203.0.113.9", now=T0 + hours(2)))

    def test_manual_unban_requires_existing_ban(self):
        self.assertFalse(self.engine.unban_ip("203.0.113.9", by="noah", now=T0))
        self._fail("203.0.113.9", "u1", T0, 10)
        self.assertTrue(self.engine.unban_ip("203.0.113.9", by="noah", now=T0))
        self.assertFalse(self.engine.is_ip_blocked("203.0.113.9", now=T0))

    # -- 内部地址排除 --------------------------------------------------------
    def test_internal_ips_never_banned(self):
        for ip in ("127.0.0.1", "127.0.0.2", "10.1.2.3", "172.16.5.6",
                   "192.168.1.100", "169.254.10.20", "::1"):
            self.assertTrue(is_internal_ip(ip), ip)
            result = self._fail(ip, f"user-{ip}", T0, 20)
            self.assertFalse(result["ip_banned"], ip)
            self.assertFalse(self.engine.is_ip_blocked(ip, now=T0), ip)
        self.assertFalse(any(e["target"].startswith("ip:127.")
                            for e in self.audit_events))

    def test_risk_top_excludes_internal_ips(self):
        self._fail("127.0.0.1", "local", T0, 20)  # 内部：失败再多也不上榜
        self._fail("203.0.113.9", "u1", T0, 3)    # 外部：上榜
        top = self.engine.risk_top(10, now=T0)
        self.assertEqual([row["ip"] for row in top], ["203.0.113.9"])
        self.assertNotIn("127.0.0.1", [row["ip"] for row in top])

    # -- 信誉分 --------------------------------------------------------------
    def test_reputation_scores_and_decays(self):
        self._fail("203.0.113.9", "u1", T0, 3)
        self.assertEqual(self.engine.reputation_score("203.0.113.9", now=T0), 30)
        self.assertEqual(self.engine.reputation_score("203.0.113.9",
                                                      now=T0 + hours(5)), 25)
        self.assertEqual(self.engine.reputation_score("127.0.0.1", now=T0), 0)

    # -- 令牌桶 --------------------------------------------------------------
    def test_token_bucket_burst_then_throttle_then_refill(self):
        cfg = DefenseConfig(bucket_capacity=5, bucket_refill_per_second=1.0)
        engine = DefenseEngine(config=cfg)
        ip, route = "203.0.113.9", "/api/auth/login"
        self.assertEqual([engine.allow_request(ip=ip, route=route, now=T0)
                          for _ in range(6)],
                         [True, True, True, True, True, False])
        self.assertTrue(engine.allow_request(ip=ip, route=route,
                                            now=T0 + timedelta(seconds=2)))

    def test_token_bucket_tightens_under_attack(self):
        cfg = DefenseConfig(bucket_capacity=4, bucket_refill_per_second=1.0,
                            tighten_factor=0.25, tighten_reputation=50)
        engine = DefenseEngine(config=cfg)
        ip = "203.0.113.9"
        # 5 次失败 -> 信誉 50，达到收紧阈值：桶容量 4*0.25=1，只能放 1 个。
        for _ in range(5):
            engine.record_login_failure(ip=ip, account="u1", now=T0)
        self.assertEqual([engine.allow_request(ip=ip, route="r", now=T0)
                          for _ in range(3)], [True, False, False])

    def test_internal_ip_not_rate_limited(self):
        engine = DefenseEngine(config=DefenseConfig(bucket_capacity=1))
        self.assertTrue(all(engine.allow_request(ip="127.0.0.1", route="r", now=T0)
                            for _ in range(10)))

    # -- allowlist -----------------------------------------------------------
    def test_allowlisted_ip_never_blocked_or_limited(self):
        cfg = DefenseConfig(bucket_capacity=1, allowlist=("203.0.113.77",))
        engine = DefenseEngine(config=cfg)
        self.assertFalse(engine.record_login_failure(
            ip="203.0.113.77", account="noah", now=T0)["ip_banned"])
        self.assertTrue(all(engine.allow_request(ip="203.0.113.77", route="r",
                                                 now=T0) for _ in range(5)))

    # -- 状态快照 ------------------------------------------------------------
    def test_status_snapshot_reflects_real_data(self):
        self._fail("203.0.113.9", "u1", T0, 10)
        snap = self.engine.status_snapshot(now=T0)
        self.assertTrue(snap["connected"])
        self.assertEqual(snap["active_ip_bans"], 1)
        self.assertEqual(snap["risk_top"][0]["ip"], "203.0.113.9")


class SocLiteUpgradeTest(unittest.TestCase):
    def setUp(self):
        self.soc = security_ops.SocLite()
        self.soc.add_rule(security_ops.SocRule(
            name="brute-force-login", description="登录爆破检测"))

    def test_new_modes_exist_and_log_only_is_default(self):
        modes = {m.value for m in security_ops.SocRuleMode}
        self.assertTrue({"log_only", "observe", "challenge", "block"} <= modes)
        self.assertEqual(self.soc.rules["brute-force-login"].mode,
                         security_ops.SocRuleMode.LOG_ONLY)

    def test_promote_requires_noah_approval(self):
        with self.assertRaises(ValueError):
            self.soc.promote_rule("brute-force-login", threshold="10/10m",
                                  baseline_days=14)
        with self.assertRaises(ValueError):
            self.soc.promote_rule("brute-force-login", threshold="10/10m",
                                  baseline_days=14, approved_by="admin")

    def test_promote_requires_7_day_baseline(self):
        with self.assertRaises(ValueError):
            self.soc.promote_rule("brute-force-login", threshold="10/10m",
                                  baseline_days=3, approved_by="noah")

    def test_promote_to_block_with_approval_and_baseline(self):
        rule = self.soc.promote_rule("brute-force-login", threshold="10/10m",
                                     baseline_days=14, approved_by="noah")
        self.assertEqual(rule.mode, security_ops.SocRuleMode.BLOCK)
        self.assertEqual(rule.approved_by, "noah")
        obs = self.soc.evaluate("brute-force-login", "10 failures")
        self.assertEqual(obs.action, "block_with_ttl")

    def test_promote_to_observe_then_challenge(self):
        rule = self.soc.promote_rule("brute-force-login", threshold="10/10m",
                                     baseline_days=14, approved_by="noah",
                                     mode=security_ops.SocRuleMode.OBSERVE)
        self.assertEqual(rule.mode, security_ops.SocRuleMode.OBSERVE)
        rule = self.soc.promote_rule("brute-force-login", threshold="10/10m",
                                     baseline_days=14, approved_by="noah",
                                     mode=security_ops.SocRuleMode.CHALLENGE)
        self.assertEqual(self.soc.evaluate("brute-force-login", "x").action,
                         "challenge")

    def test_evaluate_log_only_records_only(self):
        obs = self.soc.evaluate("brute-force-login", "1 failure")
        self.assertEqual(obs.action, "record_only")


class AgentsRosterTest(unittest.TestCase):
    def test_roster_all_unconnected_without_defense(self):
        rows = agents_mod.roster_summary()
        self.assertEqual(len(rows), 9)
        self.assertTrue(all(r["status"] == "未接通" for r in rows))

    def test_only_security_agent_connected_with_real_defense_data(self):
        engine = DefenseEngine()
        # 用真实当前时间做基点：roster_summary() 不传 now，引擎按墙钟判定
        # TTL；用过去的假时间建的状态到墙钟已过期，属测试用法错误。
        now = datetime.now(timezone.utc)
        for _ in range(10):
            engine.record_login_failure(ip="203.0.113.9", account="u1", now=now)
        rows = agents_mod.roster_summary(defense=engine)
        by_id = {r["id"]: r for r in rows}
        sec = by_id["agent-security"]
        self.assertEqual(sec["status"], "已接通（防御器实时数据）")
        self.assertEqual(sec["defense_snapshot"]["active_ip_bans"], 1)
        self.assertEqual(sec["defense_snapshot"]["risk_top"][0]["ip"],
                         "203.0.113.9")
        others = [r for r in rows if r["id"] != "agent-security"]
        self.assertTrue(all(r["status"] == "未接通" for r in others))


if __name__ == "__main__":
    unittest.main()
