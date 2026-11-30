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
import sys
import time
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
                 entitlement=True):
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
        self.charges: dict[str, int] = {}
        self.consume_calls = 0
        self.grace_used_flag = False
        self.grace_marks = 0

    def org_id_for(self, user_id):  # noqa: ARG002
        return self.org_id

    def read_balance(self, org_id):  # noqa: ARG002
        return {
            "granted": self.granted,
            "consumed": self.consumed,
            "soft_limit": self.soft_limit,
            "hard_limit": self.hard_limit,
            "overage_policy": self.overage_policy,
            "period_start_ms": self.period_start_ms,
            "period_end_ms": self.period_end_ms,
        }

    def consume(self, org_id, amount_tokens, usage_id):  # noqa: ARG002
        self.consume_calls += 1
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
