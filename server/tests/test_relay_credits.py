"""积分计费接线（P3）的测试：换算表、预检、熔断、重定价、结算。

红线（与定价文档 docs/design/relay-credits-pricing-2026-11-30.md 一致）：
1. 数字以计算器为准：锚 1 积分 = 0.0024 美元；Flash 8000 / 400000 / 2000；
   40 元 / 2000 积分 / 赚 5 元 / 成本 35 元的目标口径不变；
2. 失败请求 0 扣：没有上游 usage 就不调 consume；
3. 幂等：同一 usage_id + 同一金额只扣一次，不同金额报 409，不重复扣；
4. 余额不足先做完当前任务再提示：预检宽限 −50 积分放行，结算超支
   记递延，下次请求才拦截；已在跑的任务不受熔断影响；
5. 熔断后降级走 BYOK 而不是停服务；绝不偷换模型、绝不截断输出；
6. 无真实外发请求：上游一律由 httpx.MockTransport 冒充；
7. 密钥不进日志、不进响应、不进 billing 响应头。

运行（不需要完整仓库检出，本文件独立加载 staged 的 relay.py 与
relay_credits.py；account_api 的积分块另见 test_account_usage.py）：
    /tmp/mf-venv/bin/python -m pytest server/tests/test_relay_credits.py -v
"""
from __future__ import annotations

import importlib.util
import json
import sqlite3
import sys
import time
from contextlib import contextmanager
from datetime import date
from pathlib import Path

import httpx
import pytest
from fastapi import FastAPI
from fastapi.testclient import TestClient

SERVER_DIR = Path(__file__).resolve().parents[1]
RELAY_PATH = SERVER_DIR / "app" / "relay.py"
CREDITS_PATH = SERVER_DIR / "app" / "relay_credits.py"

TEST_KEY = "sk-test-relay-key-DO-NOT-USE-IN-PROD-7f3a9"


def _load(name, path):
    spec = importlib.util.spec_from_file_location(name, path)
    module = importlib.util.module_from_spec(spec)
    sys.modules[name] = module
    spec.loader.exec_module(module)
    return module


@pytest.fixture()
def credits():
    return _load("relay_credits", CREDITS_PATH)


@pytest.fixture()
def relay():
    module = _load("relay_under_test", RELAY_PATH)
    module.reset_circuit_breaker()
    module.reset_obfuscation_state()
    return module


@pytest.fixture()
def authed_app(relay):
    app = FastAPI()
    app.include_router(relay.router, prefix="/api/v1")
    app.dependency_overrides[relay.require_relay_identity] = lambda: {"user": {"id": "user-1"}}
    app.dependency_overrides[relay.require_relay_writer] = lambda: {"user": {"id": "user-1"}}
    return app


@pytest.fixture()
def client(authed_app):
    return TestClient(authed_app)


@pytest.fixture(autouse=True)
def _reset_injections(relay):
    yield
    relay.TEST_TRANSPORT = None
    relay.TEST_METERING = None
    relay.reset_circuit_breaker()
    relay.reset_obfuscation_state()


# ---- 假计量器：按 QuotaService.consume 的语义模拟 ---------------------

class FakeApiError(Exception):
    def __init__(self, status_code: int, code: str, message: str = ""):
        super().__init__(message)
        self.status_code = status_code
        self.code = code


class FakeMetering:
    """内存计量器：余额、幂等、超支三档与 QuotaService.consume 同语义。

    granted/consumed 是 token 账面（底层账本仍是 token）；积分只用于
    预检口径的换算，不进这里。
    """

    def __init__(self, *, granted=10_000_000, consumed=0, hard_limit=None,
                 soft_limit=None, overage_policy="reject", org_id="org-1",
                 period_start_ms=None, period_end_ms=None,
                 entitlement=True, has_balance=True):
        self.available = True
        self.org_id = org_id
        self.granted = granted
        self.consumed = consumed
        self.hard_limit = granted if hard_limit is None else hard_limit
        self.soft_limit = granted if soft_limit is None else soft_limit
        self.overage_policy = overage_policy
        now_ms = int(time.time() * 1000)
        self.period_start_ms = now_ms - 24 * 3600 * 1000 if period_start_ms is None else period_start_ms
        self.period_end_ms = now_ms + 30 * 24 * 3600 * 1000 if period_end_ms is None else period_end_ms
        self.entitlement = entitlement
        self.has_balance = has_balance  # False = 组织未配置配额：read_balance 返回 None
        self.charges: dict[str, int] = {}
        self.events: dict[str, dict | None] = {}
        self.consume_calls = 0
        self.grace_used_flag = False
        self.grace_marks = 0
        # 内存欠账表：与 _LiveMetering 的 mt_deferred_debts 同语义
        #（同一 (user_id, source_task_id) 只记一次；status open/settled）。
        self.debts: list[dict] = []
        self._debt_seq = 0

    def org_id_for(self, user_id):  # noqa: ARG002
        return self.org_id

    def has_active_entitlement(self, org_id):  # noqa: ARG002
        # 与 _LiveMetering.has_active_entitlement 同语义的内存实现：
        # 只读确认有无有效权益，不授额。entitlement=True + has_balance=False
        # 就是“有权益、新周期、未 consume”的跨月情形。
        return self.entitlement

    def read_balance(self, org_id):  # noqa: ARG002
        if not self.has_balance:
            return None
        return {
            "granted": self.granted,
            "consumed": self.consumed,
            "soft_limit": self.soft_limit,
            "hard_limit": self.hard_limit,
            "overage_policy": self.overage_policy,
            "period_start_ms": self.period_start_ms,
            "period_end_ms": self.period_end_ms,
        }

    def consume(self, org_id, amount_tokens, usage_id, event=None):  # noqa: ARG002
        self.consume_calls += 1
        self.events[usage_id] = event
        if usage_id in self.charges:
            if self.charges[usage_id] != amount_tokens:
                raise FakeApiError(409, "IDEMPOTENCY_CONFLICT", "同一 usage_id 对应了不同用量")
            return {"effect": "allow", "billed": True, "duplicate": True}
        if not self.entitlement:
            raise FakeApiError(409, "QUOTA_NOT_CONFIGURED", "当前周期没有有效配额权益")
        enough = (self.granted - self.consumed >= amount_tokens
                  and self.consumed + amount_tokens <= self.hard_limit)
        if not enough:
            if self.overage_policy == "reject":
                raise FakeApiError(409, "QUOTA_EXCEEDED", "配额不足，未执行也未扣减")
            if self.overage_policy == "throttle":
                return {"effect": "throttle", "billed": False,
                        "retry_after_ms": max(0, self.period_end_ms - int(time.time() * 1000))}
            return {"effect": "degrade", "billed": False, "route": "local"}
        self.consumed += amount_tokens
        self.charges[usage_id] = amount_tokens
        return {"effect": "allow", "billed": True, "duplicate": False}

    def grace_used(self, org_id, period_start_ms):  # noqa: ARG002
        return self.grace_used_flag

    def mark_grace(self, org_id, period_start_ms):  # noqa: ARG002
        self.grace_used_flag = True
        self.grace_marks += 1

    # ---- 递延欠账（决定 3）：与 _LiveMetering 同语义的内存实现 ----
    def record_deferred_debt(self, user_id, org_id, credits, source_task_id):
        if int(credits) <= 0 or not user_id or not source_task_id:
            return False
        for debt in self.debts:
            if (debt["user_id"] == user_id
                    and debt["source_task_id"] == source_task_id):
                return False
        self._debt_seq += 1
        self.debts.append({
            "id": f"debt-{self._debt_seq}", "user_id": user_id,
            "org_id": org_id, "credits": int(credits),
            "source_task_id": source_task_id,
            "created_at_ms": self._debt_seq, "status": "open",
        })
        return True

    def open_deferred_total(self, user_id):
        return sum(d["credits"] for d in self.debts
                   if d["user_id"] == user_id and d["status"] == "open")

    def settle_deferred_debts_on_recharge(self, user_id, recharge_credits):
        # 分配口径复用 relay_credits 的纯函数（与 _LiveMetering 同口径）。
        credits_module = sys.modules["relay_credits"]
        open_debts = [dict(d) for d in self.debts
                      if d["user_id"] == user_id and d["status"] == "open"]
        plan = credits_module.allocate_recharge_to_debts(open_debts, recharge_credits)
        settled_ids = {item["id"] for item in plan["settled"]}
        for debt in self.debts:
            if debt["id"] in settled_ids:
                debt["status"] = "settled"
        return plan


def _enable(monkeypatch, **extra):
    monkeypatch.setenv("MARGUERITE_RELAY_ENABLED", "true")
    monkeypatch.setenv("MARGUERITE_RELAY_UPSTREAM_BASE_URL", "https://upstream.invalid/v1")
    monkeypatch.setenv("MARGUERITE_RELAY_API_KEY", TEST_KEY)
    monkeypatch.setenv("MARGUERITE_RELAY_ALLOWED_MODELS", "deepseek-flash")
    monkeypatch.setenv("MARGUERITE_RELAY_MONTHLY_TOKEN_LIMIT", "1000000")
    for key, value in extra.items():
        monkeypatch.setenv(key, value)


def _mock_upstream(relay, status_code=200, payload=None):
    seen: list[httpx.Request] = []

    def handler(request: httpx.Request) -> httpx.Response:
        seen.append(request)
        body = payload if payload is not None else {
            "id": "chatcmpl-test",
            "choices": [{"message": {"role": "assistant", "content": "ok"}}],
            "usage": {"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15},
        }
        return httpx.Response(status_code, json=body)

    relay.TEST_TRANSPORT = httpx.MockTransport(handler)
    return seen


def _billing(response):
    raw = response.headers.get("X-Marguerite-Billing")
    assert raw is not None, "结算响应头缺失"
    return json.loads(raw)


# ---- 1. 换算表与锚：数字以计算器为准 ----

def test_anchor_and_table_values(credits):
    assert credits.ANCHOR_USD_PER_CREDIT == 0.0024
    assert credits.CREDIT_FACE_CNY == 0.02
    assert credits.COST_CEILING_PER_CREDIT_CNY == 0.0175
    assert credits.PACK_PRICE_CNY == 40.0
    assert credits.PACK_CREDITS == 2000
    assert credits.CREDIT_RATES["deepseek-flash"] == {
        "in_miss": 8000, "in_hit": 400000, "out": 2000}
    assert credits.CREDIT_RATES["deepseek-v4-pro"] == {
        "in_miss": 1800, "in_hit": 54000, "out": 600}
    assert credits.CREDIT_RATES["qwen3.7-plus-sg"] == {
        "in_miss": 6000, "in_hit": 30000, "out": 1500}
    assert credits.CREDIT_RATES["qwen-max-intl"] == {
        "in_miss": 1500, "in_hit": 7500, "out": 370}


def test_credits_for_usage_task_profiles(credits):
    # 定价文档 §4 任务画像（Flash，峰时参考价）：扣积分只与用量有关。
    assert credits.credits_for_usage(
        "deepseek-flash", prompt_tokens=1500, completion_tokens=800) == 1  # 日常对话
    assert credits.credits_for_usage(
        "deepseek-flash", prompt_tokens=8000, completion_tokens=3000) == 3  # 编程任务
    assert credits.credits_for_usage(
        "deepseek-flash", prompt_tokens=2000, completion_tokens=1000) == 1  # 视频提示词
    assert credits.credits_for_usage(
        "deepseek-flash", prompt_tokens=30000, completion_tokens=5000) == 7  # 办公长文档
    assert credits.credits_for_usage(
        "deepseek-flash", prompt_tokens=50000, completion_tokens=10000,
        cached_tokens=25000) == 9  # 大上下文编程（50% 缓存命中）


def test_credits_for_usage_min_one_and_unknown_model(credits):
    assert credits.credits_for_usage(
        "deepseek-flash", prompt_tokens=1, completion_tokens=0) == 1
    with pytest.raises(credits.UnknownModelError):
        credits.credits_for_usage("not-priced-model", prompt_tokens=10, completion_tokens=5)


def test_split_usage_prefers_reported_cache_hit(credits):
    # DeepSeek 风格：prompt_cache_hit_tokens。
    assert credits.split_usage({
        "prompt_tokens": 100, "completion_tokens": 10,
        "prompt_cache_hit_tokens": 40, "prompt_cache_miss_tokens": 60,
    }) == (60, 40, 10)
    # OpenAI 风格：prompt_tokens_details.cached_tokens。
    assert credits.split_usage({
        "prompt_tokens": 100, "completion_tokens": 10,
        "prompt_tokens_details": {"cached_tokens": 25},
    }) == (75, 25, 10)
    # 没报命中数：按 0 算，不估算。
    assert credits.split_usage({"prompt_tokens": 100, "completion_tokens": 10}) == (100, 0, 10)
    assert credits.split_usage(None) == (0, 0, 0)


def test_estimate_is_precheck_only(credits):
    # 80000 字符提示词 ≈ 20000 输入 token；默认输出 1024 token。
    # ceil(20000/8000 + 1024/2000) = ceil(3.012) = 4。
    assert credits.estimate_credits_for_request(
        "deepseek-flash", prompt_chars=80000) == 4
    with pytest.raises(credits.UnknownModelError):
        credits.estimate_credits_for_request("not-priced-model", prompt_chars=10)


def test_tokens_to_credits_display_rounding(credits):
    # 已用向上取整（支出只多不少），剩余/额度向下取整（余额只少不多）。
    assert credits.credits_for_tokens_used(123456) == 62
    assert credits.credits_for_tokens_used(0) == 0
    assert credits.credits_for_tokens_remaining(876544) == 438
    assert credits.credits_for_tokens_remaining(1999) == 0
    assert credits.credits_for_tokens_limit(1000000) == 500


# ---- 2. 预算预检：上限 / 宽限 / 超支三档 ----

def test_precheck_allow_and_grace(credits):
    d = credits.decide_precheck(
        estimated_credits=3, remaining_credits=10,
        overage_policy="reject", grace_used=False)
    assert d.decision == "allow"
    # 余额 > 0、缺口 ≤ 50 → 宽限放行。
    d = credits.decide_precheck(
        estimated_credits=12, remaining_credits=10,
        overage_policy="reject", grace_used=False)
    assert d.decision == "grace" and d.shortfall_credits == 2
    # 余额 = 0、预估 ≤ 50、本周期未用过宽限 → 宽限放行一次。
    d = credits.decide_precheck(
        estimated_credits=50, remaining_credits=0,
        overage_policy="reject", grace_used=False)
    assert d.decision == "grace"
    # 余额 = 0 且已用过宽限 → 按策略拒绝。
    d = credits.decide_precheck(
        estimated_credits=50, remaining_credits=0,
        overage_policy="reject", grace_used=True)
    assert d.decision == "reject"
    # 缺口 > 50 → 不适用宽限，按策略走。
    d = credits.decide_precheck(
        estimated_credits=100, remaining_credits=10,
        overage_policy="reject", grace_used=False)
    assert d.decision == "reject"


def test_precheck_overage_policies(credits):
    base = {"estimated_credits": 100, "remaining_credits": 10, "grace_used": False}
    d = credits.decide_precheck(overage_policy="reject", **base)
    assert d.decision == "reject"
    d = credits.decide_precheck(
        overage_policy="throttle", retry_after_ms=1234, **base)
    assert d.decision == "throttle" and d.retry_after_ms == 1234
    d = credits.decide_precheck(overage_policy="degrade", **base)
    assert d.decision == "degrade"
    # 未知策略值按 degrade 处理（不停服务，走 BYOK）。
    d = credits.decide_precheck(overage_policy="something-else", **base)
    assert d.decision == "degrade"


# ---- 3. 熔断 ----

def test_circuit_breaker_opens_after_threshold(credits):
    breaker = credits.RelayCircuitBreaker(failure_threshold=3, cooldown_seconds=60)
    assert breaker.allow(now=100.0) is True
    assert breaker.record_failure(now=100.0) is False
    assert breaker.record_failure(now=101.0) is False
    assert breaker.record_failure(now=102.0) is True  # 第 3 次失败打开
    assert breaker.allow(now=103.0) is False
    assert breaker.retry_after_ms(now=103.0) == 59000
    assert breaker.allow(now=162.0) is True  # 冷却 60 秒后放行
    breaker.record_success()
    assert breaker.allow(now=163.0) is True
    assert breaker.consecutive_failures == 0


# ---- 4. 重定价公告：提前 7 天 ----

def test_repricing_notice_requires_seven_days(credits):
    ok = credits.validate_repricing_notice({
        "announced_at": "2026-12-01", "effective_from": "2026-12-08",
        "summary": "换算率调整公告",
    }, today=date(2026, 12, 2))
    assert ok["days_notice"] == 7 and ok["active"] is True
    with pytest.raises(ValueError, match="7 天"):
        credits.validate_repricing_notice({
            "announced_at": "2026-12-01", "effective_from": "2026-12-07",
            "summary": "只提前 6 天",
        })
    with pytest.raises(ValueError):
        credits.validate_repricing_notice({"announced_at": "2026-12-01"})
    assert credits.validate_repricing_notice(None) is None
    assert credits.validate_repricing_notice("") is None


# ---- 5. 结算钩子：扣费、幂等、失败 0 扣、超支递延 ----

def test_hook_settles_actual_tokens(relay):
    metering = FakeMetering()
    relay.TEST_METERING = metering
    record = relay.record_usage_hook(
        user_id="user-1", model="deepseek-flash",
        usage={"prompt_tokens": 8000, "completion_tokens": 3000, "total_tokens": 11000},
        request_id="req-1", metering=metering,
    )
    assert record["recorded"] is True
    assert record["billed"] is True
    assert record["credits"] == 3  # 编程任务画像
    assert record["charged_tokens"] == 11000
    assert record["charged_credits"] == 3
    assert record["deferred_credits"] == 0
    assert record["usage_id"] == "relay:req-1"
    assert metering.consumed == 11000
    assert metering.consume_calls == 1
    assert metering.events["relay:req-1"] == {
        "request_id": "req-1", "provider": None, "model": "deepseek-flash",
        "prompt_tokens": 8000, "cached_tokens": None,
        "completion_tokens": 3000, "total_tokens": 11000, "credits": 3,
    }


def test_hook_idempotent_same_usage_id(relay):
    metering = FakeMetering()
    relay.TEST_METERING = metering
    usage = {"prompt_tokens": 8000, "completion_tokens": 3000, "total_tokens": 11000}
    first = relay.record_usage_hook(
        user_id="user-1", model="deepseek-flash", usage=usage,
        request_id="req-2", metering=metering)
    second = relay.record_usage_hook(
        user_id="user-1", model="deepseek-flash", usage=usage,
        request_id="req-2", metering=metering)
    assert first["billed"] is True and second["billed"] is True
    assert second["duplicate"] is True
    assert metering.consumed == 11000  # 只扣一次
    assert metering.consume_calls == 2  # 第二次走幂等校验，不重复扣


def test_hook_idempotency_conflict_on_different_amount(relay):
    metering = FakeMetering()
    relay.TEST_METERING = metering
    relay.record_usage_hook(
        user_id="user-1", model="deepseek-flash",
        usage={"prompt_tokens": 8000, "completion_tokens": 3000, "total_tokens": 11000},
        request_id="req-3", metering=metering)
    record = relay.record_usage_hook(
        user_id="user-1", model="deepseek-flash",
        usage={"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15},
        request_id="req-3", metering=metering)
    assert record["recorded"] is False
    assert record["reason"] == "idempotency-conflict"
    assert record["billed"] is False
    assert metering.consumed == 11000  # 未重复扣


def test_hook_failed_request_charges_zero(relay):
    metering = FakeMetering()
    relay.TEST_METERING = metering
    for usage in (None, {}, {"prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0}):
        record = relay.record_usage_hook(
            user_id="user-1", model="deepseek-flash", usage=usage,
            request_id="req-fail", metering=metering)
        assert record["billed"] is False
        assert record["reason"] == "usage-not-reported"
    assert metering.consume_calls == 0
    assert metering.consumed == 0


def test_hook_without_metering_reports_not_wired(relay):
    record = relay.record_usage_hook(
        user_id="user-1", model="deepseek-flash",
        usage={"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15})
    assert record["recorded"] is False
    assert record["reason"] == "metering-not-wired"
    assert record["billed"] is False


def test_hook_quota_not_configured(relay):
    metering = FakeMetering(entitlement=False)
    relay.TEST_METERING = metering
    record = relay.record_usage_hook(
        user_id="user-1", model="deepseek-flash",
        usage={"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15},
        request_id="req-nc", metering=metering)
    assert record["recorded"] is False
    assert record["reason"] == "quota-not-configured"
    assert record["billed"] is False


def test_hook_overdraft_caps_and_defers(relay):
    # 账面只剩 4000 token，本次实际用 15000 token：封顶扣 4000，
    # 缺口 11000 token 对应积分记递延，并写宽限标记。
    metering = FakeMetering(granted=4000, consumed=0)
    relay.TEST_METERING = metering
    record = relay.record_usage_hook(
        user_id="user-1", model="deepseek-flash",
        usage={"prompt_tokens": 10000, "completion_tokens": 5000, "total_tokens": 15000},
        request_id="req-od", metering=metering, grace_authorized=True)
    assert record["credits"] == 4  # ceil(10000/8000 + 5000/2000)
    assert record["billed"] == "partial"
    assert record["charged_tokens"] == 4000
    assert record["charged_credits"] == 2  # min(4, ceil(4000/2000))
    assert record["deferred_credits"] == 2
    assert record["reason"] == "quota-exceeded-grace"
    assert metering.consumed == 4000  # 余额扣到 0
    assert metering.grace_marks == 1


def test_hook_overdraft_with_zero_balance_defers_all(relay):
    metering = FakeMetering(granted=2000, consumed=2000)
    relay.TEST_METERING = metering
    record = relay.record_usage_hook(
        user_id="user-1", model="deepseek-flash",
        usage={"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15},
        request_id="req-od0", metering=metering, grace_authorized=True)
    assert record["billed"] is False
    assert record["charged_tokens"] == 0
    assert record["deferred_credits"] == 1
    assert metering.grace_marks == 1


# ---- 6. Handler 闭环：预检 → 转发 → 结算 → billing 响应头 ----

def test_passthrough_success_bills_and_reports_balance(client, monkeypatch, relay):
    _enable(monkeypatch)
    metering = FakeMetering()
    relay.TEST_METERING = metering
    seen = _mock_upstream(relay)
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "deepseek-flash", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 200, response.text
    assert len(seen) == 1
    billing = _billing(response)
    assert billing["billed"] is True
    assert billing["credits"] == 1  # 10/8000 + 5/2000 → ceil = 1
    assert billing["charged_credits"] == 1
    assert billing["deferred_credits"] == 0
    assert billing["balance_credits"] == (10_000_000 - 15) // 2000
    assert metering.consumed == 15
    assert TEST_KEY not in response.text
    assert TEST_KEY not in json.dumps(billing)


def test_precheck_reject_blocks_before_upstream(client, monkeypatch, relay):
    _enable(monkeypatch)
    metering = FakeMetering(granted=2000, consumed=2000, overage_policy="reject")
    metering.grace_used_flag = True  # 本周期已用过宽限
    relay.TEST_METERING = metering
    seen = _mock_upstream(relay)
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "deepseek-flash", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 409
    assert response.json()["code"] == "QUOTA_EXCEEDED"
    assert len(seen) == 0  # 超支先拒绝：上游一次也没调
    assert metering.consume_calls == 0


def test_precheck_throttle_returns_retry_after(client, monkeypatch, relay):
    _enable(monkeypatch)
    metering = FakeMetering(granted=2000, consumed=2000, overage_policy="throttle")
    metering.grace_used_flag = True
    relay.TEST_METERING = metering
    seen = _mock_upstream(relay)
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "deepseek-flash", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 429
    assert response.json()["code"] == "RELAY_QUOTA_THROTTLED"
    assert response.json()["retry_after_ms"] > 0
    assert len(seen) == 0


def test_precheck_degrade_falls_back_to_byok(client, monkeypatch, relay):
    _enable(monkeypatch)
    metering = FakeMetering(granted=2000, consumed=2000, overage_policy="degrade")
    metering.grace_used_flag = True
    relay.TEST_METERING = metering
    seen = _mock_upstream(relay)
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "deepseek-flash", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 503
    assert response.json()["code"] == "RELAY_DEGRADED_USE_BYOK"
    assert response.json()["fallback"] == "byok"
    assert len(seen) == 0


def test_grace_flow_completes_task_then_defers(client, monkeypatch, relay):
    # 余额 4000 token（2 积分），80000 字符提示词预估 4 积分：
    # 缺口 2 ≤ 50 → 宽限放行；上游实际 15000 token，结算封顶扣 4000，
    # 递延 2 积分；响应仍是 200，任务已完成。
    _enable(monkeypatch)
    metering = FakeMetering(granted=4000, consumed=0)
    relay.TEST_METERING = metering
    seen = _mock_upstream(relay, payload={
        "id": "chatcmpl-test",
        "choices": [{"message": {"role": "assistant", "content": "ok"}}],
        "usage": {"prompt_tokens": 10000, "completion_tokens": 5000, "total_tokens": 15000},
    })
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "deepseek-flash",
              "messages": [{"role": "user", "content": "x" * 80000}]},
    )
    assert response.status_code == 200, response.text
    assert len(seen) == 1
    billing = _billing(response)
    assert billing["billed"] == "partial"
    assert billing["charged_credits"] == 2
    assert billing["deferred_credits"] == 2
    assert billing["balance_credits"] == 0
    assert billing["reminder"] == "exhausted"
    assert metering.grace_marks == 1
    # 下一次请求即拦截：余额 0 + 已用宽限。
    response2 = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "deepseek-flash", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response2.status_code == 409
    assert response2.json()["code"] == "QUOTA_EXCEEDED"
    assert len(seen) == 1


def test_upstream_failure_charges_zero(client, monkeypatch, relay):
    _enable(monkeypatch)
    metering = FakeMetering()
    relay.TEST_METERING = metering
    _mock_upstream(relay, status_code=500, payload={"error": {"message": "boom"}})
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "deepseek-flash", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 500
    assert metering.consume_calls == 0  # 无 usage：0 扣
    billing = _billing(response)
    assert billing["billed"] is False
    assert billing["reason"] == "usage-not-reported"


def test_upstream_error_with_usage_settles_once(client, monkeypatch, relay):
    # 上游已计费但我方失败（报错体里带 usage）：按 usage 结算一次。
    _enable(monkeypatch)
    metering = FakeMetering()
    relay.TEST_METERING = metering
    _mock_upstream(relay, status_code=429, payload={
        "error": {"message": "slow down"},
        "usage": {"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15},
    })
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "deepseek-flash", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 429
    assert metering.consume_calls == 1
    assert metering.consumed == 15
    assert _billing(response)["billed"] is True


def test_unpriced_model_refused_even_when_allowlisted(client, monkeypatch, relay):
    _enable(monkeypatch, MARGUERITE_RELAY_ALLOWED_MODELS="pilot-model-a")
    metering = FakeMetering()
    relay.TEST_METERING = metering
    seen = _mock_upstream(relay)
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "pilot-model-a", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 503
    assert response.json()["code"] == "RELAY_MODEL_NOT_PRICED"
    assert len(seen) == 0
    assert metering.consume_calls == 0


def test_circuit_breaker_falls_back_to_byok(client, monkeypatch, relay):
    _enable(monkeypatch,
            MARGUERITE_RELAY_BREAKER_FAILURES="2",
            MARGUERITE_RELAY_BREAKER_COOLDOWN_SECONDS="60")
    metering = FakeMetering()
    relay.TEST_METERING = metering
    seen = _mock_upstream(relay, status_code=500, payload={"error": {"message": "boom"}})
    body = {"model": "deepseek-flash", "messages": [{"role": "user", "content": "hi"}]}
    assert client.post("/api/v1/relay/chat/completions", json=body).status_code == 500
    assert client.post("/api/v1/relay/chat/completions", json=body).status_code == 500
    assert len(seen) == 2
    # 两次连续 5xx 后熔断打开：第三次直接走 BYOK 回退，上游不再被调。
    response = client.post("/api/v1/relay/chat/completions", json=body)
    assert response.status_code == 503
    assert response.json()["code"] == "RELAY_CIRCUIT_OPEN"
    assert response.json()["fallback"] == "byok"
    assert response.json()["retry_after_ms"] > 0
    assert len(seen) == 2
    status = client.get("/api/v1/relay/status").json()
    assert status["credits"]["circuit_breaker"]["open"] is True


def test_status_reports_credits_without_secrets(client, monkeypatch, relay):
    _enable(monkeypatch)
    payload = client.get("/api/v1/relay/status").json()
    credits_block = payload["credits"]
    assert credits_block["table_version"] == "2026-11-30"
    assert credits_block["anchor_usd_per_credit"] == 0.0024
    assert credits_block["grace_credits"] == 50
    assert "deepseek-flash" in credits_block["priced_models"]
    assert credits_block["circuit_breaker"]["open"] is False
    assert credits_block["repricing_notice"] is None
    assert TEST_KEY not in json.dumps(payload)
    assert "upstream.invalid" not in json.dumps(payload)


def test_status_reports_repricing_notice(client, monkeypatch):
    _enable(monkeypatch, MARGUERITE_RELAY_REPRICING_NOTICE=json.dumps({
        "announced_at": "2026-12-01", "effective_from": "2026-12-08",
        "summary": "换算率调整公告",
    }))
    payload = client.get("/api/v1/relay/status").json()
    notice = payload["credits"]["repricing_notice"]
    assert notice is not None
    assert notice["days_notice"] == 7
    assert notice["summary"] == "换算率调整公告"
    assert payload["credits"]["repricing_notice_error"] is None


def test_status_reports_invalid_repricing_notice(client, monkeypatch):
    _enable(monkeypatch, MARGUERITE_RELAY_REPRICING_NOTICE=json.dumps({
        "announced_at": "2026-12-01", "effective_from": "2026-12-03",
        "summary": "只提前 2 天",
    }))
    payload = client.get("/api/v1/relay/status").json()
    assert payload["credits"]["repricing_notice"] is None
    assert "7 天" in payload["credits"]["repricing_notice_error"]


# ---- 7. 决定 2：未配置配额的组织默认拦截 ----

def test_org_quota_not_configured_constants(credits):
    assert credits.ORG_QUOTA_NOT_CONFIGURED == "ORG_QUOTA_NOT_CONFIGURED"
    assert credits.ORG_QUOTA_NOT_CONFIGURED_MESSAGE == "请管理员配置配额后使用"


def test_precheck_blocks_org_without_quota(client, monkeypatch, relay):
    # 组织有归属、无配额行且无有效权益：预检 409 拦截，
    # 上游一次也不调、一次也不扣；此前实现是静默放行。
    # 注意：光“无配额行”（has_balance=False）不够定罪——有权益、
    # 新周期、未 consume 的组织也是无当期行，见下一条跨月用例。
    _enable(monkeypatch)
    metering = FakeMetering(has_balance=False, entitlement=False)
    relay.TEST_METERING = metering
    seen = _mock_upstream(relay)
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "deepseek-flash", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 409
    assert response.json()["code"] == "ORG_QUOTA_NOT_CONFIGURED"
    assert response.json()["error"] == "请管理员配置配额后使用"
    assert len(seen) == 0
    assert metering.consume_calls == 0


def test_precheck_allows_org_with_quota(client, monkeypatch, relay):
    # 有配额行的组织：预检放行，走正常转发 + 结算。
    _enable(monkeypatch)
    metering = FakeMetering(has_balance=True)
    relay.TEST_METERING = metering
    seen = _mock_upstream(relay)
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "deepseek-flash", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 200, response.text
    assert len(seen) == 1
    assert _billing(response)["billed"] is True


def test_precheck_allows_org_with_entitlement_but_no_current_balance(
        client, monkeypatch, relay):
    # 缺口 2（跨月误报）：有有效权益、新周期、未 consume——当期无配额行
    # （read_balance 为 None），预检不得报 ORG_QUOTA_NOT_CONFIGURED；
    # 放行走正常转发 + 结算（结算时 consume 授当期额度）。
    _enable(monkeypatch)
    metering = FakeMetering(has_balance=False, entitlement=True)
    relay.TEST_METERING = metering
    seen = _mock_upstream(relay)
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "deepseek-flash", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 200, response.text
    assert len(seen) == 1
    assert _billing(response)["billed"] is True
    assert metering.consume_calls == 1


def test_precheck_blocks_org_without_entitlement(client, monkeypatch, relay):
    # 缺口 2 的另一支：无配额行且无有效权益——决定 2 的行为一字不改：
    # 预检 409 + ORG_QUOTA_NOT_CONFIGURED + 原文案，上游一次也不调。
    _enable(monkeypatch)
    metering = FakeMetering(has_balance=False, entitlement=False)
    relay.TEST_METERING = metering
    seen = _mock_upstream(relay)
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "deepseek-flash", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 409
    assert response.json()["code"] == "ORG_QUOTA_NOT_CONFIGURED"
    assert response.json()["error"] == "请管理员配置配额后使用"
    assert len(seen) == 0
    assert metering.consume_calls == 0


# ---- 8. 决定 3：递延欠账表 mt_deferred_debts ----

def test_deferred_debt_cap(credits):
    assert credits.DEFERRED_DEBT_CAP_CREDITS == 500
    assert credits.deferred_debt_blocked(499) is False
    assert credits.deferred_debt_blocked(500) is True
    assert credits.deferred_debt_blocked(501) is True
    assert credits.DEFERRED_DEBT_LIMIT_CODE == "DEFERRED_DEBT_LIMIT_REACHED"


def test_allocate_recharge_settles_oldest_first(credits):
    debts = [
        {"id": "b", "credits": 300, "created_at_ms": 2},
        {"id": "a", "credits": 200, "created_at_ms": 1},
    ]
    plan = credits.allocate_recharge_to_debts(debts, 500)
    assert [s["id"] for s in plan["settled"]] == ["a", "b"]
    assert plan["settled_credits"] == 500
    assert plan["remaining_credits"] == 0


def test_allocate_recharge_stops_when_next_debt_not_fully_covered(credits):
    # 只整笔结清：250 只能结清 200 的旧账，剩余 50 记入余额，不拆笔。
    debts = [
        {"id": "a", "credits": 200, "created_at_ms": 1},
        {"id": "b", "credits": 300, "created_at_ms": 2},
    ]
    plan = credits.allocate_recharge_to_debts(debts, 250)
    assert plan["settled"] == [{"id": "a", "credits": 200}]
    assert plan["settled_credits"] == 200
    assert plan["remaining_credits"] == 50


def test_allocate_recharge_zero_and_empty(credits):
    assert credits.allocate_recharge_to_debts(
        [{"id": "a", "credits": 10, "created_at_ms": 1}], 0) == {
        "settled": [], "settled_credits": 0, "remaining_credits": 0}
    assert credits.allocate_recharge_to_debts([], 100) == {
        "settled": [], "settled_credits": 0, "remaining_credits": 100}


def test_hook_overdraft_persists_deferred_debt(relay):
    # 与 test_hook_overdraft_caps_and_defers 同口径：超支 2 积分记入欠账表。
    metering = FakeMetering(granted=4000, consumed=0)
    relay.TEST_METERING = metering
    record = relay.record_usage_hook(
        user_id="user-1", model="deepseek-flash",
        usage={"prompt_tokens": 10000, "completion_tokens": 5000, "total_tokens": 15000},
        request_id="req-od", metering=metering, grace_authorized=True)
    assert record["deferred_credits"] == 2
    assert record["debt_recorded"] is True
    assert len(metering.debts) == 1
    assert metering.debts[0]["credits"] == 2
    assert metering.debts[0]["source_task_id"] == "relay:req-od"
    assert metering.debts[0]["status"] == "open"
    assert metering.open_deferred_total("user-1") == 2


def test_hook_overdraft_without_debt_method_still_settles(relay):
    # 旧计量器没有 record_deferred_debt：结算仍照常，只是不落欠账表。
    class OldMetering(FakeMetering):
        record_deferred_debt = None  # type: ignore[assignment]
        open_deferred_total = None  # type: ignore[assignment]

    metering = OldMetering(granted=4000, consumed=0)
    relay.TEST_METERING = metering
    record = relay.record_usage_hook(
        user_id="user-1", model="deepseek-flash",
        usage={"prompt_tokens": 10000, "completion_tokens": 5000, "total_tokens": 15000},
        request_id="req-od-old", metering=metering, grace_authorized=True)
    assert record["deferred_credits"] == 2
    assert record["debt_recorded"] is False


def test_precheck_blocks_when_deferred_debt_at_cap(client, monkeypatch, relay):
    # 未结欠账达 500 上限：新任务直接拦截并提示充值，上游一次也不调。
    _enable(monkeypatch)
    metering = FakeMetering()
    assert metering.record_deferred_debt("user-1", "org-1", 500, "relay:req-old") is True
    relay.TEST_METERING = metering
    seen = _mock_upstream(relay)
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "deepseek-flash", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 409
    assert response.json()["code"] == "DEFERRED_DEBT_LIMIT_REACHED"
    assert "充值" in response.json()["error"]
    assert len(seen) == 0
    assert metering.consume_calls == 0


def test_precheck_allows_when_deferred_debt_below_cap(client, monkeypatch, relay):
    # 未结欠账 499（未达上限）：正常放行。
    _enable(monkeypatch)
    metering = FakeMetering()
    assert metering.record_deferred_debt("user-1", "org-1", 499, "relay:req-old") is True
    relay.TEST_METERING = metering
    seen = _mock_upstream(relay)
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "deepseek-flash", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 200, response.text
    assert len(seen) == 1


def test_settle_on_recharge_oldest_first(credits, relay):
    # 充值抵扣：2000 积分先结清 200 + 300 两笔旧账，剩余 1500 才入余额。
    metering = FakeMetering()
    relay.TEST_METERING = metering
    assert metering.record_deferred_debt("user-1", "org-1", 200, "relay:req-a") is True
    assert metering.record_deferred_debt("user-1", "org-1", 300, "relay:req-b") is True
    plan = metering.settle_deferred_debts_on_recharge("user-1", 2000)
    assert [s["id"] for s in plan["settled"]] == ["debt-1", "debt-2"]
    assert plan["settled_credits"] == 500
    assert plan["remaining_credits"] == 1500
    assert metering.open_deferred_total("user-1") == 0


# ---- 9. 决定 3：_LiveMetering + 012 迁移的真实 SQLite 落表 ----

class _MemoryDb:
    """sqlite3 内存库 + connection()/transaction() 上下文（模拟仓库 Database 最小接口）。"""

    def __init__(self):
        self._conn = sqlite3.connect(":memory:")
        self._conn.row_factory = sqlite3.Row

    @contextmanager
    def connection(self):
        yield self._conn

    @contextmanager
    def transaction(self):
        try:
            yield self._conn
            self._conn.commit()
        except Exception:
            self._conn.rollback()
            raise


def test_live_metering_deferred_debts_sqlite(relay):
    migration = (SERVER_DIR / "app" / "multitenant" / "migrations"
                 / "012_deferred_debts.sql").read_text(encoding="utf-8")
    db = _MemoryDb()
    with db.connection() as connection:
        connection.executescript(migration)
    metering = relay._LiveMetering(db, "org-1", "user-1")
    assert metering.open_deferred_total("user-1") == 0
    assert metering.record_deferred_debt("user-1", "org-1", 200, "relay:req-a") is True
    # 同一 (user_id, source_task_id) 只记一次：重复记账返回 False。
    assert metering.record_deferred_debt("user-1", "org-1", 200, "relay:req-a") is False
    assert metering.record_deferred_debt("user-1", "org-1", 300, "relay:req-b") is True
    # 非正数不记账。
    assert metering.record_deferred_debt("user-1", "org-1", 0, "relay:req-c") is False
    assert metering.open_deferred_total("user-1") == 500
    # 充值 300：只整笔结清最早的 200，剩余 100 记入余额。
    plan = metering.settle_deferred_debts_on_recharge("user-1", 300)
    assert plan["settled_credits"] == 200
    assert plan["remaining_credits"] == 100
    assert metering.open_deferred_total("user-1") == 300
    with db.connection() as connection:
        rows = connection.execute(
            "SELECT source_task_id,status,settled_at_ms FROM mt_deferred_debts "
            "ORDER BY created_at_ms").fetchall()
    assert rows[0]["status"] == "settled"
    assert rows[0]["settled_at_ms"] is not None
    assert rows[1]["status"] == "open"
    assert rows[1]["settled_at_ms"] is None
    # 再充 500：结清剩下的 300，剩余 200 入余额，未结归零。
    plan = metering.settle_deferred_debts_on_recharge("user-1", 500)
    assert plan["settled_credits"] == 300
    assert plan["remaining_credits"] == 200
    assert metering.open_deferred_total("user-1") == 0


# ---- 10. 缺口 2：_LiveMetering.has_active_entitlement 真实 SQLite ----

def test_live_metering_has_active_entitlement_sqlite(relay):
    # 只读权益判定与 QuotaService.ensure_period 同一条 SQL（JOIN + WHERE），
    # 但绝不授额：查完 mt_quota_balances 仍是空的，不产生余额行与 grant 流水。
    init_sql = (SERVER_DIR / "app" / "multitenant" / "migrations"
                / "001_init.sql").read_text(encoding="utf-8")
    db = _MemoryDb()
    with db.connection() as connection:
        connection.executescript(init_sql)
        connection.execute(
            """INSERT INTO mt_plans
               (code,version,name,price_minor,currency,token_quota,edg_quota,
                quota_period,token_soft_limit,token_hard_limit,
                edg_soft_limit,edg_hard_limit,
                token_overage_policy,edg_overage_policy,active,updated_at_ms)
               VALUES('personal_commercial',1,'入门',3900,'CNY',3000000,0,
                'month',3000000,3000000,0,0,'reject','reject',1,0)"""
        )
    now_ms = int(time.time() * 1000)
    metering = relay._LiveMetering(db, "org-1", "user-1")
    # 无任何权益行 → False。
    assert metering.has_active_entitlement("org-1") is False
    with db.connection() as connection:
        # 有效权益（已生效、未到期）→ True；试用组织跨月就是这一支。
        connection.execute(
            """INSERT INTO mt_entitlements
               (id,org_id,plan_code,plan_version,source_order_id,status,
                starts_at_ms,ends_at_ms,revoked_at_ms,created_at_ms)
               VALUES('ent-1','org-1','personal_commercial',1,'order-1','active',
                ?,NULL,NULL,?)""",
            (now_ms - 24 * 3600 * 1000, now_ms - 24 * 3600 * 1000),
        )
    assert metering.has_active_entitlement("org-1") is True
    with db.connection() as connection:
        # 已过期（ends_at 已过）→ False。
        connection.execute(
            "UPDATE mt_entitlements SET ends_at_ms=? WHERE id='ent-1'",
            (now_ms - 1000,),
        )
    assert metering.has_active_entitlement("org-1") is False
    with db.connection() as connection:
        # 未到期但已撤销 → False。
        connection.execute(
            "UPDATE mt_entitlements SET ends_at_ms=NULL,status='revoked' WHERE id='ent-1'",
        )
    assert metering.has_active_entitlement("org-1") is False
    with db.connection() as connection:
        # 尚未生效（starts_at 在未来）→ False。
        connection.execute(
            """UPDATE mt_entitlements SET status='active',starts_at_ms=?
               WHERE id='ent-1'""",
            (now_ms + 3600 * 1000,),
        )
    assert metering.has_active_entitlement("org-1") is False
    # 全程只读：没有余额行、没有 grant 流水。
    with db.connection() as connection:
        assert connection.execute(
            "SELECT COUNT(*) FROM mt_quota_balances").fetchone()[0] == 0
        assert connection.execute(
            "SELECT COUNT(*) FROM mt_quota_ledger").fetchone()[0] == 0
