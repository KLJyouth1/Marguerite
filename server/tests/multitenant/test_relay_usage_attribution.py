from __future__ import annotations

import base64
import hashlib
import hmac
import json

import httpx

from app import relay
from app.multitenant.db import Database

from .conftest import PASSWORD, mt_client as mt_client  # noqa: F401 - 显式注册夹具

USAGE_PATH = "/api/v1/account/usage/events"
SECRET = "task5-usage-context-test-secret"
MODEL = "deepseek-flash"


def _register(client, email: str) -> dict:
    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    response = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": "Relay Attribution Org",
        "device_name": "pytest-relay-attribution", "agreements": agreements,
    })
    assert response.status_code == 201, response.text
    client.cookies.clear()
    return response.json()


def _bearer(client, account: dict) -> dict[str, str]:
    response = client.post("/api/v1/auth/mobile/login", json={
        "email": account["user"]["email"], "password": PASSWORD,
        "device_name": "pytest-relay-attribution",
    })
    assert response.status_code == 200, response.text
    return {"Authorization": f"Bearer {response.json()['access_token']}"}


def _b64url(raw: bytes) -> str:
    return base64.urlsafe_b64encode(raw).decode("ascii").rstrip("=")


def _sign_payload(payload: dict, *, secret: str = SECRET) -> str:
    payload_segment = _b64url(json.dumps(
        payload, ensure_ascii=False, sort_keys=True, separators=(",", ":")
    ).encode("utf-8"))
    signature = hmac.new(
        secret.encode("utf-8"), f"v1.{payload_segment}".encode("ascii"), hashlib.sha256
    ).digest()
    return f"v1.{payload_segment}.{_b64url(signature)}"


def _context_token(user_id: str, raw_body: bytes, context: dict, *,
                   secret: str = SECRET) -> str:
    return _sign_payload({
        "v": 1,
        "user_id": user_id,
        "body_sha256": hashlib.sha256(raw_body).hexdigest(),
        "context": context,
    }, secret=secret)


def _enable_relay(monkeypatch) -> None:
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "false")
    monkeypatch.setenv("MARGUERITE_RELAY_ENABLED", "true")
    monkeypatch.setenv("MARGUERITE_RELAY_UPSTREAM_BASE_URL", "https://upstream.invalid/v1")
    monkeypatch.setenv("MARGUERITE_RELAY_API_KEY", "sk-test-relay-secret-not-logged")
    monkeypatch.setenv("MARGUERITE_RELAY_ALLOWED_MODELS", MODEL)
    monkeypatch.setenv("MARGUERITE_RELAY_MONTHLY_TOKEN_LIMIT", "1000000")
    monkeypatch.setenv("MARGUERITE_RELAY_USAGE_CONTEXT_SECRET", SECRET)
    monkeypatch.setattr(relay, "TEST_METERING", None)
    relay.reset_circuit_breaker()
    relay.reset_obfuscation_state()


def _mock_upstream(monkeypatch, usage: dict | None = None, *,
                   status_code: int = 200, response_id: str | None = None):
    calls: list[httpx.Request] = []
    response_number = 0

    def handler(request: httpx.Request) -> httpx.Response:
        nonlocal response_number
        response_number += 1
        calls.append(request)
        body = {
            "id": response_id or f"chatcmpl-task5-{response_number}",
            "choices": [{"message": {"role": "assistant", "content": "ok"}}],
        }
        if usage is not None:
            body["usage"] = usage
        return httpx.Response(status_code, json=body)

    transport = httpx.MockTransport(handler)
    monkeypatch.setattr(relay, "TEST_TRANSPORT", transport)
    return calls


def _body(**extra) -> dict:
    return {
        "model": MODEL,
        "messages": [{"role": "user", "content": "task5 fixed prompt"}],
        **extra,
    }


def _post(client, headers: dict[str, str], body: dict, *,
          user_id: str | None = None, context: dict | None = None,
          token: str | None = None):
    raw_body = json.dumps(body, ensure_ascii=False, separators=(",", ":")).encode("utf-8")
    request_headers = {**headers, "Content-Type": "application/json"}
    if token is None and context is not None:
        assert user_id is not None
        token = _context_token(user_id, raw_body, context)
    if token is not None:
        request_headers[relay.USAGE_CONTEXT_HEADER] = token
    return client.post(
        "/api/v1/relay/chat/completions", content=raw_body, headers=request_headers
    )


def _events(client, headers: dict[str, str], org_id: str) -> list[dict]:
    response = client.get(USAGE_PATH, headers=headers, params={"org_id": org_id})
    assert response.status_code == 200, response.text
    return response.json()["events"]


def test_conversation_default_ignores_client_forged_category_and_ids(
        mt_client, monkeypatch):
    _enable_relay(monkeypatch)
    account = _register(mt_client, "relay-conversation@example.invalid")
    headers = _bearer(mt_client, account)
    calls = _mock_upstream(monkeypatch, {
        "prompt_tokens": 100,
        "completion_tokens": 30,
        "total_tokens": 130,
        "prompt_tokens_details": {"cached_tokens": 20},
    })
    forged = _body(**{
        "category": "task",
        "task_id": "json-task-must-be-ignored",
        "run_id": "json-run-must-be-ignored",
        "mcp_server": "json-mcp-must-be-ignored",
        "session_id": "json-session-must-be-ignored",
        "request_id": "json-request-must-be-ignored",
        "provider": "json-provider-must-be-ignored",
        "credits": 999999,
        "amount_minor": 888888,
        "currency": "USD",
    })
    response = _post(
        mt_client,
        {
            **headers,
            # 普通客户端可能尝试的所有自报通道：均不得成为可信证据。
            "X-Marguerite-Category": "task",
            "X-Marguerite-Task-Id": "header-task-must-be-ignored",
            "X-Marguerite-Run-Id": "header-run-must-be-ignored",
            "X-Marguerite-Mcp-Server": "header-mcp-must-be-ignored",
            "X-Marguerite-Session-Id": "header-session-must-be-ignored",
        },
        forged,
    )
    assert response.status_code == 200, response.text
    assert len(calls) == 1

    events = _events(mt_client, headers, account["memberships"][0]["org_id"])
    assert len(events) == 1
    event = events[0]
    assert event["category"] == "conversation"
    assert event["category_reason"] == "trusted_relay_default_conversation"
    assert event["context_source"] == "relay_conversation"
    assert event["request_id"] == "chatcmpl-task5-1"
    assert event["provider"] is None
    assert event["model"] == MODEL
    assert event["task_id"] is None and event["run_id"] is None
    assert event["mcp_server"] is None and event["tool_name"] is None
    assert event["session_id"] is None and event["conversation_id"] is None
    assert event["prompt_tokens"] == 100
    assert event["cached_tokens"] == 20
    assert event["completion_tokens"] == 30
    assert event["total_tokens"] == 130
    assert event["usage_amount"] == 130
    assert event["credits"] is not None and event["credits"] > 0
    assert event["amount_minor"] is None and event["currency"] is None
    assert event["pricing_status"] == "price_not_reported"


def test_signed_task_mcp_other_and_missing_context_persist_real_audit_fields(
        mt_client, monkeypatch):
    _enable_relay(monkeypatch)
    account = _register(mt_client, "relay-classes@example.invalid")
    headers = _bearer(mt_client, account)
    user_id = account["user"]["id"]
    org_id = account["memberships"][0]["org_id"]
    _mock_upstream(monkeypatch, {
        "prompt_tokens": 40, "completion_tokens": 10, "total_tokens": 50,
    })
    cases = [
        ("task", {
            "request_id": "trusted-request-task",
            "task_id": "task-1", "run_id": "run-1",
            "session_id": "session-task", "category": "task",
            "provider": "rust-gateway",
        }),
        ("mcp", {
            "request_id": "trusted-request-mcp",
            "mcp_server": "filesystem", "tool_name": "read_file",
            "conversation_id": "conversation-mcp", "category": "mcp",
            "provider": "pyengine",
        }),
        ("other", {
            "request_id": "trusted-request-other",
            "category": "other", "context_source": "other",
        }),
        ("unclassified", {
            "request_id": "trusted-request-unclassified",
            "provider": "pyengine",
        }),
        ("tool-only", {
            "request_id": "trusted-request-tool-only",
            "tool_name": "read_file",
        }),
    ]
    for index, (_, context) in enumerate(cases):
        body = _body(case_index=index)
        response = _post(
            mt_client, headers, body, user_id=user_id, context=context
        )
        assert response.status_code == 200, response.text

    events = _events(mt_client, headers, org_id)
    assert len(events) == 5
    by_request = {event["request_id"]: event for event in events}
    task = by_request["trusted-request-task"]
    assert task["category"] == "task"
    assert task["category_reason"] == "task_or_run_context"
    assert task["task_id"] == "task-1" and task["run_id"] == "run-1"
    assert task["session_id"] == "session-task"
    assert task["provider"] == "rust-gateway"

    mcp = by_request["trusted-request-mcp"]
    assert mcp["category"] == "mcp"
    assert mcp["category_reason"] == "mcp_tool_context"
    assert mcp["mcp_server"] == "filesystem" and mcp["tool_name"] == "read_file"
    assert mcp["conversation_id"] == "conversation-mcp"
    assert mcp["provider"] == "pyengine"

    other = by_request["trusted-request-other"]
    assert other["category"] == "other"
    assert other["category_reason"] == "trusted_other_context"

    missing = by_request["trusted-request-unclassified"]
    assert missing["category"] == "unclassified"
    assert missing["category_reason"] == "missing_business_context"
    assert missing["task_id"] is None and missing["mcp_server"] is None

    tool_only = by_request["trusted-request-tool-only"]
    assert tool_only["category"] == "unclassified"
    assert tool_only["tool_name"] == "read_file"
    assert tool_only["mcp_server"] is None

    with Database(mt_client.app.state.settings.database_url).connection() as connection:
        consumed = connection.execute(
            "SELECT consumed FROM mt_quota_balances WHERE org_id=?", (org_id,)
        ).fetchone()["consumed"]
    assert consumed == 250


def test_usage_context_signature_binds_user_and_exact_body(mt_client, monkeypatch):
    _enable_relay(monkeypatch)
    account = _register(mt_client, "relay-signature@example.invalid")
    headers = _bearer(mt_client, account)
    user_id = account["user"]["id"]
    org_id = account["memberships"][0]["org_id"]
    calls = _mock_upstream(monkeypatch, {
        "prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15,
    })
    body = _body()
    raw_body = json.dumps(body, ensure_ascii=False, separators=(",", ":")).encode()
    context = {"category": "task", "task_id": "task-signed"}

    wrong_body = _context_token(user_id, raw_body + b" ", context)
    response = _post(mt_client, headers, body, token=wrong_body)
    assert response.status_code == 403
    assert response.json()["code"] == "RELAY_USAGE_CONTEXT_BODY_MISMATCH"

    wrong_user = _context_token("another-user", raw_body, context)
    response = _post(mt_client, headers, body, token=wrong_user)
    assert response.status_code == 403
    assert response.json()["code"] == "RELAY_USAGE_CONTEXT_USER_MISMATCH"

    forbidden = _context_token(user_id, raw_body, {
        "category": "other", "model": "forged-model",
        "credits": 999999, "amount_minor": 888888, "currency": "USD",
    })
    response = _post(mt_client, headers, body, token=forbidden)
    assert response.status_code == 422
    assert response.json()["code"] == "RELAY_USAGE_CONTEXT_FIELD_FORBIDDEN"

    valid = _context_token(user_id, raw_body, context)
    header, payload, signature = valid.split(".")
    # 改首字符而不是末字符：base64url 末字符的低位可能是未使用填充位，
    # 改动后仍可能解码出同一串签名字节（夹具必须确保签名真的被改坏）。
    tampered = f"{header}.{payload}.{'A' if signature[0] != 'A' else 'B'}{signature[1:]}"
    response = _post(mt_client, headers, body, token=tampered)
    assert response.status_code == 403
    assert response.json()["code"] == "RELAY_USAGE_CONTEXT_SIGNATURE_INVALID"

    # 未签名的高优先级上下文头也不能被当作可信内部关联。
    response = _post(
        mt_client, headers, body,
        token=json.dumps({"category": "task", "task_id": "forged"}),
    )
    assert response.status_code == 403
    assert response.json()["code"] == "RELAY_USAGE_CONTEXT_INVALID"
    assert calls == []
    assert _events(mt_client, headers, org_id) == []


def test_task_and_mcp_context_require_auditable_evidence(mt_client, monkeypatch):
    _enable_relay(monkeypatch)
    account = _register(mt_client, "relay-evidence@example.invalid")
    headers = _bearer(mt_client, account)
    user_id = account["user"]["id"]
    calls = _mock_upstream(monkeypatch, {
        "prompt_tokens": 10, "completion_tokens": 5, "total_tokens": 15,
    })
    for context in (
        {"category": "task", "request_id": "req-task-no-id"},
        {"category": "mcp", "request_id": "req-mcp-no-tool"},
        {"category": "task", "task_id": "task-no-request"},
        {"context_source": "task", "request_id": "req-source-task-no-id"},
        {"context_source": "mcp", "request_id": "req-source-mcp-no-tool"},
    ):
        response = _post(
            mt_client, headers, _body(), user_id=user_id, context=context
        )
        assert response.status_code == 422
        assert response.json()["code"] in {
            "RELAY_USAGE_CONTEXT_EVIDENCE_REQUIRED",
            "RELAY_USAGE_CONTEXT_REQUEST_ID_REQUIRED",
        }
    assert calls == []


def test_same_trusted_request_replay_consumes_and_counts_once(mt_client, monkeypatch):
    _enable_relay(monkeypatch)
    account = _register(mt_client, "relay-replay@example.invalid")
    headers = _bearer(mt_client, account)
    user_id = account["user"]["id"]
    org_id = account["memberships"][0]["org_id"]
    _mock_upstream(monkeypatch, {
        "prompt_tokens": 12, "completion_tokens": 8, "total_tokens": 20,
    })
    context = {"request_id": "stable-run-request-1", "run_id": "run-replay"}
    body = _body()
    first = _post(mt_client, headers, body, user_id=user_id, context=context)
    second = _post(mt_client, headers, body, user_id=user_id, context=context)
    assert first.status_code == second.status_code == 200
    events = _events(mt_client, headers, org_id)
    assert len(events) == 1
    assert events[0]["request_id"] == "stable-run-request-1"
    assert events[0]["run_id"] == "run-replay"
    assert events[0]["usage_amount"] == 20
    with Database(mt_client.app.state.settings.database_url).connection() as connection:
        assert connection.execute(
            "SELECT COUNT(*) FROM mt_quota_ledger WHERE source_type='usage'"
        ).fetchone()[0] == 1
        assert connection.execute(
            "SELECT consumed FROM mt_quota_balances WHERE org_id=?", (org_id,)
        ).fetchone()["consumed"] == 20


def test_same_upstream_request_id_replay_is_idempotent(mt_client, monkeypatch):
    _enable_relay(monkeypatch)
    account = _register(mt_client, "relay-upstream-replay@example.invalid")
    headers = _bearer(mt_client, account)
    org_id = account["memberships"][0]["org_id"]
    _mock_upstream(monkeypatch, {
        "prompt_tokens": 11, "completion_tokens": 4, "total_tokens": 15,
    }, response_id="chatcmpl-same-upstream-request")
    body = _body()
    first = _post(mt_client, headers, body)
    second = _post(mt_client, headers, body)
    assert first.status_code == second.status_code == 200
    events = _events(mt_client, headers, org_id)
    assert len(events) == 1
    assert events[0]["request_id"] == "chatcmpl-same-upstream-request"
    with Database(mt_client.app.state.settings.database_url).connection() as connection:
        assert connection.execute(
            "SELECT COUNT(*) FROM mt_quota_ledger WHERE source_type='usage'"
        ).fetchone()[0] == 1
        assert connection.execute(
            "SELECT consumed FROM mt_quota_balances WHERE org_id=?", (org_id,)
        ).fetchone()["consumed"] == 15


def test_internal_hook_without_context_is_unclassified_not_conversation(
        mt_client, monkeypatch):
    _enable_relay(monkeypatch)
    account = _register(mt_client, "relay-internal-missing@example.invalid")
    org_id = account["memberships"][0]["org_id"]
    database = Database(mt_client.app.state.settings.database_url)
    meter = relay._LiveMetering(database, org_id, account["user"]["id"])
    record = relay.record_usage_hook(
        user_id=account["user"]["id"], model=MODEL,
        usage={"prompt_tokens": 7, "completion_tokens": 3, "total_tokens": 10},
        request_id="internal-no-context", metering=meter,
        event={"request_id": "internal-no-context"},
    )
    assert record["billed"] is True
    with database.connection() as connection:
        row = connection.execute(
            "SELECT category,category_reason,model FROM mt_usage_events "
            "WHERE request_id='internal-no-context'"
        ).fetchone()
    assert row["category"] == "unclassified"
    assert row["category_reason"] == "missing_business_context"
    assert row["model"] == MODEL


def test_missing_upstream_usage_and_failed_response_do_not_estimate_or_charge(
        mt_client, monkeypatch):
    _enable_relay(monkeypatch)
    account = _register(mt_client, "relay-no-usage@example.invalid")
    headers = _bearer(mt_client, account)
    org_id = account["memberships"][0]["org_id"]
    _mock_upstream(monkeypatch, None)
    ok = _post(mt_client, headers, _body())
    assert ok.status_code == 200, ok.text
    assert json.loads(ok.headers["X-Marguerite-Billing"])["reason"] == "usage-not-reported"

    _mock_upstream(monkeypatch, None, status_code=500)
    failed = _post(mt_client, headers, _body())
    assert failed.status_code == 500
    assert json.loads(failed.headers["X-Marguerite-Billing"])["reason"] == "usage-not-reported"
    assert _events(mt_client, headers, org_id) == []
    with Database(mt_client.app.state.settings.database_url).connection() as connection:
        row = connection.execute(
            "SELECT consumed FROM mt_quota_balances WHERE org_id=?", (org_id,)
        ).fetchone()
    assert row is None or row["consumed"] == 0


def test_language_neutral_context_vector_is_stable():
    """固定 JSON 序列化与 HMAC 向量，供 Rust/pyengine 逐字节对照。

    注意：跨语言发送方必须使用这里的紧凑、键排序、非 ASCII 原样 UTF-8
    序列化；body_sha256 则直接哈希实际发送的原始字节。
    """
    raw_body = b'{"model":"deepseek-flash","messages":[]}'
    fixed_token = (
        "v1.eyJib2R5X3NoYTI1NiI6ImQ5OGM0MDI0NTcwZDU1OTQzZDJkYzg0YmFjN2ZjOGZm"
        "NGNlOGEzMjZjYzA3M2ZhMjU4ZTYzYjNkYzZlZWM1NjIiLCJjb250ZXh0Ijp7ImNhdG"
        "Vnb3J5IjoidGFzayIsInJlcXVlc3RfaWQiOiJyZXF1ZXN0LWZpeGVkIiwicnVuX2lk"
        "IjoicnVuLWZpeGVkIn0sInVzZXJfaWQiOiJ1c2VyLWZpeGVkIiwidiI6MX0."
        "W3IihWal7OjdVb1hKFvOBMB5D1rYCNNYu0xw_XbGAxE"
    )
    verified = relay.verify_usage_context(
        fixed_token, user_id="user-fixed", raw_body=raw_body, secret=SECRET
    )
    assert verified == {
        "request_id": "request-fixed", "run_id": "run-fixed", "category": "task",
    }
    assert _context_token("user-fixed", raw_body, {
        "request_id": "request-fixed", "run_id": "run-fixed", "category": "task",
    }) == fixed_token
