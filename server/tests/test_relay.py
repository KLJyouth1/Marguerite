"""模型转发 relay 模块的测试（L0/L1 限定版）。

红线（与 DECISION.md 一致）：
1. 默认关闭：不设 MARGUERITE_RELAY_ENABLED 就拒绝服务；
2. 无真实外发请求：上游一律由 httpx.MockTransport 冒充，上游地址用
   ``https://upstream.invalid``（真实网络下 DNS 即失败），并断言
   mock 只收到恰好一次请求；
3. 密钥不进日志、不进响应：caplog 与响应体里都不得出现密钥原文，
   提示词原文也不得进日志；
4. 上游报错原样透传：状态码与错误体不改写、不编造；
5. 上游不可达 → 502，不把内部异常细节泄露给客户端；
6. 用量记账钩子本批不写账：``recorded`` 恒为 False，不得谎称已扣费。

运行（不需要完整仓库检出，本文件独立加载 staged 的 relay.py）：
    /tmp/mf-venv/bin/python -m pytest server/tests/test_relay.py -v
完整仓库检出上另跑：``pytest server/tests/test_account_usage.py``（回归）。
"""
from __future__ import annotations

import importlib.util
import json
import logging
import sys
from pathlib import Path

import httpx
import pytest
from fastapi import FastAPI
from fastapi.testclient import TestClient

RELAY_PATH = Path(__file__).resolve().parents[1] / "app" / "relay.py"

TEST_KEY = "sk-test-relay-key-DO-NOT-USE-IN-PROD-7f3a9"
TEST_SECRET_PROMPT = "PROMPT-TEXT-MUST-NOT-APPEAR-IN-LOGS-8842"


def _load_relay():
    spec = importlib.util.spec_from_file_location("relay_under_test", RELAY_PATH)
    module = importlib.util.module_from_spec(spec)
    # dataclasses 在类创建时查 sys.modules[cls.__module__]，先注册再执行。
    sys.modules["relay_under_test"] = module
    spec.loader.exec_module(module)
    return module


@pytest.fixture()
def relay():
    return _load_relay()


@pytest.fixture()
def authed_app(relay):
    """挂载 relay 路由、鉴权依赖被桩替掉的最小 FastAPI 应用。"""
    app = FastAPI()
    app.include_router(relay.router, prefix="/api/v1")
    app.dependency_overrides[relay.require_relay_identity] = lambda: {"user": {"id": "user-1"}}
    app.dependency_overrides[relay.require_relay_writer] = lambda: {"user": {"id": "user-1"}}
    return app


@pytest.fixture()
def client(authed_app):
    return TestClient(authed_app)


@pytest.fixture()
def anon_app(relay):
    """不覆盖鉴权依赖的应用：用于验证未登录 → 401。"""
    app = FastAPI()
    app.include_router(relay.router, prefix="/api/v1")
    return app


@pytest.fixture()
def anon_client(anon_app):
    return TestClient(anon_app)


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


@pytest.fixture(autouse=True)
def _reset_transport(relay):
    yield
    relay.TEST_TRANSPORT = None
    relay.reset_circuit_breaker()


# ---- 1. 默认关闭 ----

def test_disabled_by_default(client, monkeypatch):
    for var in ("MARGUERITE_RELAY_ENABLED", "MARGUERITE_RELAY_UPSTREAM_BASE_URL",
                "MARGUERITE_RELAY_API_KEY", "MARGUERITE_RELAY_ALLOWED_MODELS",
                "MARGUERITE_RELAY_MONTHLY_TOKEN_LIMIT"):
        monkeypatch.delenv(var, raising=False)
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "pilot-model-a", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 503
    assert response.json()["code"] == "RELAY_DISABLED"


def test_status_reports_disabled_by_default(client, monkeypatch):
    monkeypatch.delenv("MARGUERITE_RELAY_ENABLED", raising=False)
    payload = client.get("/api/v1/relay/status").json()
    assert payload["enabled"] is False
    assert payload["allowed_models"] == []
    assert TEST_KEY not in json.dumps(payload)


# ---- 2. 未登录 → 401 ----

def test_relay_requires_session(anon_client):
    assert anon_client.get("/api/v1/relay/status").status_code == 401
    assert anon_client.post(
        "/api/v1/relay/chat/completions", json={"model": "x", "messages": []}
    ).status_code == 401


# ---- 3. 配置门禁 ----

def test_enabled_without_upstream_is_not_configured(client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_RELAY_ENABLED", "true")
    monkeypatch.delenv("MARGUERITE_RELAY_UPSTREAM_BASE_URL", raising=False)
    monkeypatch.delenv("MARGUERITE_RELAY_API_KEY", raising=False)
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "pilot-model-a", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 503
    assert response.json()["code"] == "RELAY_NOT_CONFIGURED"


def test_budget_not_approved_refuses(client, monkeypatch):
    _enable(monkeypatch, MARGUERITE_RELAY_MONTHLY_TOKEN_LIMIT="0")
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "pilot-model-a", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 503
    assert response.json()["code"] == "RELAY_BUDGET_NOT_APPROVED"


def test_http_upstream_rejected_by_default(client, monkeypatch):
    _enable(monkeypatch, MARGUERITE_RELAY_UPSTREAM_BASE_URL="http://upstream.invalid/v1")
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "pilot-model-a", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 503
    assert response.json()["code"] == "RELAY_UPSTREAM_SCHEME_INVALID"


def test_model_not_in_allowlist(client, monkeypatch):
    _enable(monkeypatch)
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "some-other-model", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 403
    assert response.json()["code"] == "RELAY_MODEL_NOT_ALLOWED"


def test_streaming_unsupported(client, monkeypatch):
    _enable(monkeypatch)
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "pilot-model-a", "messages": [{"role": "user", "content": "hi"}], "stream": True},
    )
    assert response.status_code == 400
    assert response.json()["code"] == "RELAY_STREAM_UNSUPPORTED"


def test_invalid_body_and_missing_model(client, monkeypatch):
    _enable(monkeypatch)
    assert client.post(
        "/api/v1/relay/chat/completions", content=b"{not json",
        headers={"Content-Type": "application/json"},
    ).json()["code"] == "RELAY_BODY_INVALID"
    assert client.post(
        "/api/v1/relay/chat/completions",
        json={"messages": [{"role": "user", "content": "hi"}]},
    ).json()["code"] == "RELAY_MODEL_REQUIRED"


# ---- 4. 成功透传：只发固定 4 个头，不转发客户端原始头 ----

def test_passthrough_success_sends_minimal_headers(client, monkeypatch, relay, caplog):
    _enable(monkeypatch)
    seen = _mock_upstream(relay)
    with caplog.at_level(logging.INFO, logger="marguerite.relay"):
        response = client.post(
            "/api/v1/relay/chat/completions",
            json={"model": "pilot-model-a",
                  "messages": [{"role": "user", "content": TEST_SECRET_PROMPT}]},
            headers={"Authorization": "Bearer client-forged-token",
                     "X-Custom-Fingerprint": "must-not-forward",
                     "User-Agent": "FakeBrowser/9.9"},
        )
    assert response.status_code == 200, response.text
    assert response.json()["choices"][0]["message"]["content"] == "ok"
    # 无真实外发：mock 上游恰好收到一次请求。
    assert len(seen) == 1
    upstream_request = seen[0]
    assert str(upstream_request.url) == "https://upstream.invalid/v1/chat/completions"
    headers = {k.lower(): v for k, v in upstream_request.headers.items()}
    # L1 最小头集：只发这 4 个头；客户端伪造的 Authorization 与指纹头不得透传。
    assert headers["authorization"] == f"Bearer {TEST_KEY}"
    assert headers["content-type"] == "application/json"
    assert headers["accept"] == "application/json"
    assert headers["user-agent"] == "Marguerite-Relay/1.0"
    assert "x-custom-fingerprint" not in headers
    assert headers["authorization"] != "Bearer client-forged-token"
    # 请求体原样透传。
    assert json.loads(upstream_request.content)["model"] == "pilot-model-a"
    # 日志只含元数据：密钥与提示词原文都不得出现。
    assert TEST_KEY not in caplog.text
    assert TEST_SECRET_PROMPT not in caplog.text
    assert "model=pilot-model-a" in caplog.text
    assert "status=200" in caplog.text
    # 响应体里也不得出现密钥。
    assert TEST_KEY not in response.text


# ---- 5. 上游报错原样透传 / 上游不可达 → 502 ----

def test_upstream_error_passthrough_verbatim(client, monkeypatch, relay):
    _enable(monkeypatch)
    error_body = {"error": {"message": "quota exceeded at upstream", "code": "insufficient_quota"}}
    _mock_upstream(relay, status_code=429, payload=error_body)
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "pilot-model-a", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 429
    assert response.json() == error_body


def test_upstream_unreachable_is_502_without_internals(client, monkeypatch, relay):
    _enable(monkeypatch)

    def handler(request: httpx.Request) -> httpx.Response:
        raise httpx.ConnectError("connection refused by upstream.invalid", request=request)

    relay.TEST_TRANSPORT = httpx.MockTransport(handler)
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "pilot-model-a", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 502
    assert response.json()["code"] == "RELAY_UPSTREAM_UNAVAILABLE"
    assert "upstream.invalid" not in response.text
    assert "connection refused" not in response.text


# ---- 6. 用量钩子本批不写账；状态端点不泄露密钥 ----

def test_usage_hook_does_not_record(relay):
    record = relay.record_usage_hook(
        user_id="user-1", model="pilot-model-a",
        usage={"prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15},
    )
    assert record["recorded"] is False
    assert record["reason"] == "metering-not-wired"
    assert record["total_tokens"] == 15


def test_status_never_exposes_key(client, monkeypatch):
    _enable(monkeypatch)
    payload = client.get("/api/v1/relay/status").json()
    assert payload["enabled"] is True
    assert payload["key_configured"] is True
    assert payload["budget_approved"] is True
    assert payload["allowed_models"] == ["pilot-model-a"]
    assert TEST_KEY not in json.dumps(payload)
    assert "upstream.invalid" not in json.dumps(payload)


def test_body_too_large(client, monkeypatch):
    _enable(monkeypatch, MARGUERITE_RELAY_MAX_BODY_BYTES="10")
    response = client.post(
        "/api/v1/relay/chat/completions",
        json={"model": "pilot-model-a", "messages": [{"role": "user", "content": "hi"}]},
    )
    assert response.status_code == 413
    assert response.json()["code"] == "RELAY_BODY_TOO_LARGE"
