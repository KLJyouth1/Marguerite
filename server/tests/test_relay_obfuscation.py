"""模型转发 L2/L3 指纹混淆的测试（默认关闭、显式开启才生效）。

红线（与 DECISION.md §11/§12 一致）：
1. 默认关闭：不设 MARGUERITE_RELAY_OBFUSCATION_ENABLED 时，转发行为与
   L0/L1 一字不差（头顺序、请求体原样、状态报 L1）；
2. 非法配置值回退关闭：级别/档案/轮换/抖动/HTTP/2 配错了，请求仍以 L1
   成功转发，不以 503 拒绝；但状态接口必须如实披露回退（level 报 L1，
   obfuscation_config_error 报原因），绝不把 L1 伪装成 L2/L3；
3. 显式开启后特征确实被改写：头顺序轮换、TLS 档案轮换、出口代理轮换、
   抖动、L3 scrub 均可观测；
4. 密钥与设备真实标识不进日志、不进响应：caplog 与响应体里不得出现
   密钥原文、被 scrub 的设备标识值；
5. 无真实外发请求：上游一律由 httpx.MockTransport 冒充（同 test_relay.py）；
   出口代理在 mock 下只做到方案级轮换（transport 被 MockTransport 顶替，
   代理本身未真实拨号），真实 egress 须 staging 验证，不得声称已实测。

运行：/tmp/mf-venv/bin/python -m pytest server/tests/test_relay_obfuscation.py -v
"""
from __future__ import annotations

import importlib.util
import json
import logging
import ssl
import sys
from pathlib import Path

import httpx
import pytest
from fastapi import FastAPI
from fastapi.testclient import TestClient

RELAY_PATH = Path(__file__).resolve().parents[1] / "app" / "relay.py"

TEST_KEY = "sk-test-relay-key-DO-NOT-USE-IN-PROD-7f3a9"
TEST_SECRET_PROMPT = "PROMPT-TEXT-MUST-NOT-APPEAR-IN-LOGS-8842"
DEVICE_ID = "DEVICE-ID-VALUE-MUST-NOT-LEAVE-5731"
FINGERPRINT_VALUE = "FINGERPRINT-VALUE-MUST-NOT-LEAVE-9024"
L1_ORDER = ["authorization", "content-type", "accept", "user-agent"]


def _load_relay():
    spec = importlib.util.spec_from_file_location("relay_obf_under_test", RELAY_PATH)
    module = importlib.util.module_from_spec(spec)
    sys.modules["relay_obf_under_test"] = module
    spec.loader.exec_module(module)
    return module


@pytest.fixture()
def relay():
    module = _load_relay()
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
def _reset_transport_and_sleeper(relay):
    original_sleeper = relay.SLEEPER
    yield
    relay.TEST_TRANSPORT = None
    relay.SLEEPER = original_sleeper
    relay.reset_obfuscation_state()
    relay.reset_circuit_breaker()


def _enable(monkeypatch, **extra):
    monkeypatch.setenv("MARGUERITE_RELAY_ENABLED", "true")
    monkeypatch.setenv("MARGUERITE_RELAY_UPSTREAM_BASE_URL", "https://upstream.invalid/v1")
    monkeypatch.setenv("MARGUERITE_RELAY_API_KEY", TEST_KEY)
    monkeypatch.setenv("MARGUERITE_RELAY_ALLOWED_MODELS", "pilot-model-a")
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


def _post(client, body=None):
    payload = {"model": "pilot-model-a",
               "messages": [{"role": "user", "content": TEST_SECRET_PROMPT}]}
    if body:
        payload.update(body)
    return client.post("/api/v1/relay/chat/completions", json=payload)


def _header_names(request: httpx.Request) -> list[str]:
    """上游收到的 4 个业务头的顺序（httpx 自动补的 host/accept-encoding/
    connection 不在断言范围内，只看业务头集的相对顺序）。"""
    wanted = {"authorization", "content-type", "accept", "user-agent"}
    return [k.lower() for k, _ in request.headers.items() if k.lower() in wanted]


# ---- 1. 默认关闭：与 L0/L1 一字不差 ----

def test_disabled_by_default_is_l1(client, monkeypatch, relay):
    _enable(monkeypatch)
    seen = _mock_upstream(relay)
    response = _post(client, {"device_id": DEVICE_ID})
    assert response.status_code == 200, response.text
    assert len(seen) == 1
    # 头：仍是 L1 基准顺序，值不变。
    assert _header_names(seen[0]) == L1_ORDER
    # 请求体原样透传：关闭时 device_id 不动（L0/L1 行为）。
    assert json.loads(seen[0].content)["device_id"] == DEVICE_ID
    status = client.get("/api/v1/relay/status").json()
    assert status["obfuscation_enabled"] is False
    assert status["obfuscation_level"] == "L1"
    assert status["obfuscation_requested_level"] is None
    assert status["obfuscation_config_error"] is None


def test_status_reports_l1_when_relay_disabled(client, monkeypatch):
    monkeypatch.delenv("MARGUERITE_RELAY_OBFUSCATION_ENABLED", raising=False)
    payload = client.get("/api/v1/relay/status").json()
    assert payload["obfuscation_level"] == "L1"
    assert payload["obfuscation_config_error"] is None


# ---- 2. 显式开启：状态如实披露级别 ----

def test_status_discloses_l2_and_l3(client, monkeypatch):
    _enable(monkeypatch,
            MARGUERITE_RELAY_OBFUSCATION_ENABLED="true",
            MARGUERITE_RELAY_OBFUSCATION_LEVEL="L2")
    payload = client.get("/api/v1/relay/status").json()
    assert payload["obfuscation_enabled"] is True
    assert payload["obfuscation_level"] == "L2"
    assert payload["obfuscation_requested_level"] == "L2"
    assert payload["obfuscation_config_error"] is None
    assert TEST_KEY not in json.dumps(payload)

    monkeypatch.setenv("MARGUERITE_RELAY_OBFUSCATION_LEVEL", "L3")
    payload = client.get("/api/v1/relay/status").json()
    assert payload["obfuscation_level"] == "L3"
    assert payload["obfuscation_requested_level"] == "L3"


# ---- 3. 头顺序轮换：同 4 个头、顺序确实变了 ----

def test_l2_header_order_rotation_changes_order(client, monkeypatch, relay):
    _enable(monkeypatch,
            MARGUERITE_RELAY_OBFUSCATION_ENABLED="true",
            MARGUERITE_RELAY_OBFUSCATION_LEVEL="L2",
            MARGUERITE_RELAY_TLS_ROTATION="round-robin",
            MARGUERITE_RELAY_HEADER_ORDER_ROTATION="true")
    seen = _mock_upstream(relay)
    for _ in range(4):
        assert _post(client).status_code == 200
    orders = [_header_names(request) for request in seen]
    assert len(seen) == 4
    # 每个请求仍是那 4 个头（集不变），且 4 次顺序不全相同（轮换生效）。
    assert all(sorted(order) == sorted(L1_ORDER) for order in orders)
    assert len({tuple(order) for order in orders}) > 1
    assert L1_ORDER in orders  # round-robin 首档 shift=0，仍回到基准顺序


def test_l2_without_rotation_keeps_l1_order(client, monkeypatch, relay):
    _enable(monkeypatch,
            MARGUERITE_RELAY_OBFUSCATION_ENABLED="true",
            MARGUERITE_RELAY_OBFUSCATION_LEVEL="L2")
    seen = _mock_upstream(relay)
    assert _post(client).status_code == 200
    assert _header_names(seen[0]) == L1_ORDER


# ---- 4. TLS 档案：轮换与上下文构造 ----

def test_tls_profile_rotation_round_robin(relay):
    settings = relay.RelaySettings(
        obfuscation_enabled=True, obfuscation_level="L2",
        tls_profiles=["standard", "modern", "compat"], tls_rotation="round-robin")
    relay.reset_obfuscation_state()
    profiles = [relay.plan_obfuscation(settings).tls_profile for _ in range(4)]
    assert profiles == ["standard", "modern", "compat", "standard"]


def test_tls_profile_fixed_picks_first(relay):
    settings = relay.RelaySettings(
        obfuscation_enabled=True, obfuscation_level="L2",
        tls_profiles=["compat", "standard"], tls_rotation="fixed")
    assert relay.plan_obfuscation(settings).tls_profile == "compat"


def test_build_tls_context_versions(relay):
    standard = relay.build_tls_context("standard")
    assert standard.minimum_version == ssl.TLSVersion.TLSv1_2
    assert standard.maximum_version == ssl.TLSVersion.TLSv1_3
    modern = relay.build_tls_context("modern")
    assert modern.minimum_version == ssl.TLSVersion.TLSv1_3
    assert modern.maximum_version == ssl.TLSVersion.TLSv1_3
    relay.build_tls_context("compat")  # 显式套件列表在本机 OpenSSL 上可建
    with pytest.raises(ValueError):
        relay.build_tls_context("not-a-profile")


# ---- 5. 出口代理轮换（方案级；mock 下不真实拨号） ----

def test_egress_proxy_rotation_round_robin(relay):
    settings = relay.RelaySettings(
        obfuscation_enabled=True, obfuscation_level="L2",
        egress_proxies=["http://proxy-a.invalid:8080", "http://proxy-b.invalid:8080"],
        tls_rotation="round-robin")
    relay.reset_obfuscation_state()
    plans = [relay.plan_obfuscation(settings) for _ in range(3)]
    assert [p.egress_proxy for p in plans] == [
        "http://proxy-a.invalid:8080", "http://proxy-b.invalid:8080",
        "http://proxy-a.invalid:8080"]
    assert [p.egress_index for p in plans] == [0, 1, 0]


def test_l2_with_proxy_config_still_forwards_via_mock(client, monkeypatch, relay, caplog):
    _enable(monkeypatch,
            MARGUERITE_RELAY_OBFUSCATION_ENABLED="true",
            MARGUERITE_RELAY_OBFUSCATION_LEVEL="L2",
            MARGUERITE_RELAY_EGRESS_PROXIES="http://proxy-a.invalid:8080")
    seen = _mock_upstream(relay)
    with caplog.at_level(logging.INFO, logger="marguerite.relay"):
        assert _post(client).status_code == 200
    assert len(seen) == 1
    # 代理 URL 只进配置，不进日志、不进响应。
    assert "proxy-a.invalid" not in caplog.text
    assert "proxy-a.invalid" not in seen[0].url.path
    assert "egress=0" in caplog.text


# ---- 6. 抖动：确实睡了，且在上限内 ----

def test_l2_jitter_sleeps_within_limit(client, monkeypatch, relay):
    sleeps: list[float] = []
    relay.SLEEPER = sleeps.append
    _enable(monkeypatch,
            MARGUERITE_RELAY_OBFUSCATION_ENABLED="true",
            MARGUERITE_RELAY_OBFUSCATION_LEVEL="L2",
            MARGUERITE_RELAY_JITTER_MAX_MS="100",
            MARGUERITE_RELAY_OBFUSCATION_SEED="7")
    relay.reset_obfuscation_state()
    seen = _mock_upstream(relay)
    assert _post(client).status_code == 200
    assert len(sleeps) == 1
    assert 0.0 <= sleeps[0] <= 0.1


def test_no_jitter_when_disabled(client, monkeypatch, relay):
    sleeps: list[float] = []
    relay.SLEEPER = sleeps.append
    _enable(monkeypatch)
    _mock_upstream(relay)
    assert _post(client).status_code == 200
    assert sleeps == []


# ---- 7. L3 scrub：顶层设备标识不出境，嵌套不动，值不进日志 ----

def test_l3_scrubs_top_level_device_fields(client, monkeypatch, relay, caplog):
    _enable(monkeypatch,
            MARGUERITE_RELAY_OBFUSCATION_ENABLED="true",
            MARGUERITE_RELAY_OBFUSCATION_LEVEL="L3")
    seen = _mock_upstream(relay)
    body = {"device_id": DEVICE_ID, "fingerprint": FINGERPRINT_VALUE,
            "custom": "keep-me",
            "messages": [{"role": "user", "content": "hi",
                          "device_id": "nested-stays"}]}
    with caplog.at_level(logging.INFO, logger="marguerite.relay"):
        response = client.post("/api/v1/relay/chat/completions",
                               json={"model": "pilot-model-a", **body})
    assert response.status_code == 200, response.text
    forwarded = json.loads(seen[0].content)
    assert "device_id" not in forwarded
    assert "fingerprint" not in forwarded
    assert forwarded["custom"] == "keep-me"
    # 只 scrub 顶层：messages 里的同名字段是用户内容，不动。
    assert forwarded["messages"][0]["device_id"] == "nested-stays"
    # 被删的值既不进日志也不进响应。
    assert DEVICE_ID not in caplog.text
    assert FINGERPRINT_VALUE not in caplog.text
    assert DEVICE_ID not in response.text
    assert "scrubbed=2" in caplog.text


def test_scrub_device_fields_unit(relay):
    cleaned, removed = relay.scrub_device_fields(
        {"model": "m", "device_id": "x", "keep": 1}, ["device_id", "mac_address"])
    assert cleaned == {"model": "m", "keep": 1}
    assert removed == 1
    cleaned, removed = relay.scrub_device_fields({"model": "m"}, ["device_id"])
    assert removed == 0


# ---- 8. 非法配置值回退关闭（不 503，仍以 L1 转发；状态如实披露） ----

@pytest.mark.parametrize("extra,reason_part", [
    ({"MARGUERITE_RELAY_OBFUSCATION_LEVEL": "L9"}, "L2 或 L3"),
    ({"MARGUERITE_RELAY_TLS_PROFILES": "no-such-profile"}, "未知的 TLS 档案"),
    ({"MARGUERITE_RELAY_TLS_ROTATION": "sideways"}, "fixed / round-robin / random"),
    ({"MARGUERITE_RELAY_JITTER_MAX_MS": "99999"}, "抖动上限"),
    ({"MARGUERITE_RELAY_HTTP2": "true"}, "h2"),
])
def test_invalid_obfuscation_config_falls_back_to_l1(
        client, monkeypatch, relay, extra, reason_part):
    _enable(monkeypatch, MARGUERITE_RELAY_OBFUSCATION_ENABLED="true", **extra)
    if extra.get("MARGUERITE_RELAY_HTTP2") == "true":
        # 该参数固定验证「缺少 h2 时回退」；开发机安装 h2 后不能让环境
        # 把用例变成合法 HTTP/2 配置。只模拟依赖缺失，不改变其他配置分支。
        original_find_spec = relay.importlib.util.find_spec
        monkeypatch.setattr(
            relay.importlib.util, "find_spec",
            lambda name: None if name == "h2" else original_find_spec(name),
        )
    seen = _mock_upstream(relay)
    response = _post(client)
    # 回退：请求不被拒绝，仍以 L1 成功转发。
    assert response.status_code == 200, response.text
    assert _header_names(seen[0]) == L1_ORDER
    # 披露：状态报生效级别 L1 + 回退原因，不伪装成 L2。
    status = client.get("/api/v1/relay/status").json()
    assert status["obfuscation_level"] == "L1"
    assert status["obfuscation_config_error"] is not None
    assert reason_part in status["obfuscation_config_error"]
    assert TEST_KEY not in json.dumps(status)


def test_effective_obfuscation_unit(relay):
    off = relay.RelaySettings(obfuscation_enabled=False)
    assert off.effective_obfuscation() == ("L1", None)
    bad = relay.RelaySettings(obfuscation_enabled=True, obfuscation_level="L9")
    level, error = bad.effective_obfuscation()
    assert level == "L1" and error is not None and "L2 或 L3" in error
    good = relay.RelaySettings(obfuscation_enabled=True, obfuscation_level="L3")
    assert good.effective_obfuscation() == ("L3", None)


# ---- 9. 开启混淆时密钥仍不进日志；Authorization 仍是服务端密钥 ----

def test_key_never_in_logs_with_obfuscation_on(client, monkeypatch, relay, caplog):
    _enable(monkeypatch,
            MARGUERITE_RELAY_OBFUSCATION_ENABLED="true",
            MARGUERITE_RELAY_OBFUSCATION_LEVEL="L2",
            MARGUERITE_RELAY_HEADER_ORDER_ROTATION="true")
    seen = _mock_upstream(relay)
    with caplog.at_level(logging.INFO, logger="marguerite.relay"):
        response = client.post(
            "/api/v1/relay/chat/completions",
            json={"model": "pilot-model-a",
                  "messages": [{"role": "user", "content": TEST_SECRET_PROMPT}]},
            headers={"Authorization": "Bearer client-forged-token",
                     "User-Agent": "FakeBrowser/9.9"})
    assert response.status_code == 200, response.text
    headers = {k.lower(): v for k, v in seen[0].headers.items()}
    assert headers["authorization"] == f"Bearer {TEST_KEY}"
    assert headers["user-agent"] == "Marguerite-Relay/1.0"
    assert headers["authorization"] != "Bearer client-forged-token"
    assert TEST_KEY not in caplog.text
    assert TEST_SECRET_PROMPT not in caplog.text
    assert TEST_KEY not in response.text
    assert "obf=L2" in caplog.text
