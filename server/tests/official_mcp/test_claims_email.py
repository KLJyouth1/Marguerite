from __future__ import annotations

import json
from typing import Any

from fastapi.testclient import TestClient

from app.official_mcp import claims as claim_service

from .conftest import rows


def _claim_context(submit) -> dict[str, Any]:
    body = submit().json()
    claim = body["claim"]
    return {
        "key": body["key"],
        "key_id": body["key_info"]["id"],
        "claim_id": claim["id"],
        "token": claim["token"],
        "application_id": body["application"]["id"],
    }


def _consume(client: TestClient, token: str):
    return client.post("/api/mcp/v1/claims/consume", json={"token": token})


def test_claim_is_one_time_bound_to_user_and_email(client: TestClient, submit, identity_state):
    context = _claim_context(submit)

    identity_state["user_id"] = "usr_bob"
    other = _consume(client, context["token"])
    assert other.status_code == 403
    assert other.json()["code"] == "CLAIM_OWNER_MISMATCH"

    identity_state["user_id"] = "usr_alice"
    identity_state["email_verified"] = False
    unverified = _consume(client, context["token"])
    assert unverified.status_code == 403
    assert unverified.json()["code"] == "EMAIL_NOT_VERIFIED"

    identity_state["email_verified"] = True
    success = _consume(client, context["token"])
    assert success.status_code == 200, success.text
    assert success.json()["key"] == context["key"]
    assert success.headers["cache-control"] == "no-store"

    replay = _consume(client, context["token"])
    assert replay.status_code == 409
    assert replay.json()["code"] == "CLAIM_ALREADY_USED"
    assert context["key"] not in replay.text

    claim_rows = rows(client.app.state.mcp_db_provider(None), "mcp_claim_tokens")
    assert claim_rows[0]["consumed_at_ms"] is not None
    assert claim_rows[0]["consumed_by_user_id"] == "usr_alice"


def test_expired_and_unknown_claim_rejected(client: TestClient, submit, database):
    context = _claim_context(submit)
    with database.transaction() as connection:
        connection.execute(
            "UPDATE mcp_claim_tokens SET expires_at_ms=0 WHERE id=?", (context["claim_id"],)
        )
    expired = _consume(client, context["token"])
    assert expired.status_code == 410
    assert expired.json()["code"] == "CLAIM_EXPIRED"
    unknown = _consume(client, "mcpclaim_does_not_exist")
    assert unknown.status_code == 404


def test_email_failure_retry_uses_same_key_and_new_link(
    client: TestClient, submit, database, sender
):
    context = _claim_context(submit)
    sender.fail_times = 1
    settings = {
        "endpoint": "https://mcp.example.invalid/api/mcp/v1",
        "claim_base_url": "https://example.invalid/account/mcp/claim",
        "docs_url": "https://example.invalid/docs/mcp",
    }
    with database.transaction() as connection:
        failed = claim_service.deliver_claim_email(
            connection, context["claim_id"], sender=sender, token=context["token"], **settings
        )
    assert failed["delivery_status"] == "failed"
    assert failed["last_error_code"] == "SMTP_SEND_FAILED"
    assert len(rows(database, "mcp_api_keys")) == 1
    assert len(rows(database, "mcp_claim_tokens")) == 1

    with database.transaction() as connection:
        retried = claim_service.retry_failed_delivery(
            connection, context["claim_id"], sender=sender, **settings
        )
    assert retried["delivery_status"] == "sent"
    assert retried["delivery_attempts"] == 2
    assert retried["sent_at_ms"] is not None

    messages = sender.messages
    assert len(messages) == 1
    message = messages[0]
    assert context["key"] not in message["text"]
    assert context["key"] not in (message["html"] or "")
    assert context["token"] not in message["text"]  # 重试轮换后旧链接不应出现在新邮件
    assert "mcpclaim_" in message["text"]
    assert "15 分钟" in message["text"]
    assert "不构成投资建议" in message["text"]

    claims = rows(database, "mcp_claim_tokens")
    assert len(claims) == 1
    assert claims[0]["token_hash"] != claim_service.hash_token(context["token"])
    # 旧链接已被替换，不能领取；从新邮件提取的新链接可领取。
    old_link = _consume(client, context["token"])
    assert old_link.status_code == 404

    new_token = message["text"].split("token=", 1)[1].split()[0].strip()
    new_token = new_token.rstrip(")").rstrip("\n")
    # URL quoting 只编码保留字符；token 为 URL-safe，通常可直接取得。
    from urllib.parse import unquote
    new_token = unquote(new_token)
    success = _consume(client, new_token)
    assert success.status_code == 200, success.text
    assert success.json()["key"] == context["key"]
    assert len(rows(database, "mcp_api_keys")) == 1


def test_email_auto_delivery_failure_does_not_rollback_application(
    client: TestClient, submit, database, sender
):
    client.app.state.mcp_auto_email = True
    sender.fail_times = 1
    response = submit(idempotency_key="idem-email-failure")
    assert response.status_code == 201, response.text
    assert response.json()["application"]["status"] == "approved"
    assert len(rows(database, "mcp_api_keys")) == 1
    outbox = rows(database, "mcp_claim_tokens")
    assert outbox[0]["delivery_status"] == "failed"
    assert outbox[0]["last_error_code"] == "SMTP_SEND_FAILED"


def test_claim_url_accepts_full_configured_page():
    url = claim_service.build_claim_url(
        "https://example.invalid/mcp-claim.html", "mcpclaim_abc"
    )
    assert url == "https://example.invalid/mcp-claim.html?token=mcpclaim_abc"
    root_url = claim_service.build_claim_url("https://example.invalid/", "mcpclaim_abc")
    assert root_url == "https://example.invalid/account/mcp/claim?token=mcpclaim_abc"


def test_claim_cipher_required_and_hash_only_token(client: TestClient, submit, database):
    context = _claim_context(submit)
    claim = rows(database, "mcp_claim_tokens")[0]
    assert claim["token_hash"] != context["token"]
    assert len(claim["token_hash"]) == 64
    assert context["token"] not in json.dumps(claim)
    client.app.state.mcp_claim_cipher = None
    response = _consume(client, context["token"])
    assert response.status_code == 503
    assert response.json()["code"] == "MCP_CLAIM_CIPHER_NOT_CONFIGURED"
