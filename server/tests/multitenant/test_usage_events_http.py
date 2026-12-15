from __future__ import annotations

from datetime import datetime, timedelta, timezone

from app.multitenant.quota import QuotaService
from app.multitenant.util import now_ms

from .conftest import PASSWORD

USAGE_PATH = "/api/v1/account/usage/events"
SUMMARY_PATH = "/api/v1/account/usage/summary"


def _period_of(at_ms: int) -> str:
    """at_ms 所属账期（Asia/Shanghai，与 quota.period_bounds 同一时区口径）。"""
    return datetime.fromtimestamp(at_ms / 1000, timezone(timedelta(hours=8))).strftime("%Y-%m")


def _now_pair() -> tuple[int, str]:
    """消费时刻必须落在注册之后：注册试用权益的 starts_at_ms 就是注册时刻
    （billing.trials.grant_registration_trial 用 now_ms()），早于它的时刻查不到有效权益，
    QuotaService.ensure_period 直接 409 QUOTA_NOT_CONFIGURED。写死历史时刻会让整份用例
    在那个时刻之后永久变红（2026-12-15 12:00 之后实测必红），故取「当前时刻 + 1s」，
    并由同一时刻推账期，避免查询账期与事件账期错位。"""
    at = now_ms() + 1_000
    return at, _period_of(at)


def _register(client, email: str) -> dict:
    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    response = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": "Usage HTTP Org",
        "device_name": "pytest-usage-http", "agreements": agreements,
    })
    assert response.status_code == 201, response.status_code
    client.cookies.clear()
    return response.json()


def _bearer(client, account: dict) -> dict[str, str]:
    response = client.post("/api/v1/auth/mobile/login", json={
        "email": account["user"]["email"], "password": PASSWORD,
        "device_name": "pytest-usage-http",
    })
    assert response.status_code == 200, response.status_code
    return {"Authorization": f"Bearer {response.json()['access_token']}"}


def _consume(client, account: dict, usage_id: str, amount: int, event: dict, at_ms: int) -> None:
    from app.multitenant.db import Database
    service = QuotaService(Database(client.app.state.settings.database_url))
    service.consume(
        account["user"]["id"], account["memberships"][0]["org_id"], "token", amount, usage_id,
        now_ms=at_ms, event=event,
    )


def test_http_events_summary_filters_auth_and_cross_org_404(mt_client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "false")
    owner = _register(mt_client, "usage-http-owner@example.invalid")
    outsider = _register(mt_client, "usage-http-outsider@example.invalid")
    owner_headers = _bearer(mt_client, owner)
    outsider_headers = _bearer(mt_client, outsider)
    at, period = _now_pair()

    assert mt_client.get(USAGE_PATH).status_code == 401

    _consume(mt_client, owner, "http-conv", 100, {
        "request_id": "http-req-conv", "model": "deepseek-flash",
        "session_id": "http-session", "credits": 2,
    }, at)
    _consume(mt_client, owner, "http-task", 200, {
        "request_id": "http-req-task", "model": "unknown-model",
        "task_id": "http-task-1", "run_id": "http-run-1",
        "amount_minor": 300, "currency": "CNY",
    }, at)

    response = mt_client.get(
        SUMMARY_PATH, headers=owner_headers,
        params={"period": period, "org_id": owner["memberships"][0]["org_id"]},
    )
    assert response.status_code == 200, response.text
    summary = response.json()
    assert summary["schema_version"] == "usage-events/v1"
    assert summary["totals"]["event_count"] == 2
    assert summary["totals"]["known_usage_amount"] == 300
    assert summary["totals"]["amount_minor"] is None
    assert summary["totals"]["amount_reason"] == "one_or_more_events_have_no_reported_amount"
    assert {item["category"]: item["event_count"] for item in summary["categories"]} == {
        "conversation": 1, "task": 1,
    }
    assert "events" not in summary and "next_cursor" not in summary

    events = mt_client.get(
        USAGE_PATH, headers=owner_headers,
        params={"period": period, "category": "task", "model": "unknown-model"},
    )
    assert events.status_code == 200, events.text
    body = events.json()
    assert body["totals"]["event_count"] == 1
    assert body["events"][0]["request_id"] == "http-req-task"
    assert body["events"][0]["task_id"] == "http-task-1"
    assert body["events"][0]["run_id"] == "http-run-1"
    assert body["events"][0]["model_status"] == "unknown"
    assert body["events"][0]["amount_minor"] == 300
    assert body["events"][0]["currency"] == "CNY"
    assert body["events"][0]["traffic_class"] == "production"

    denied = mt_client.get(
        SUMMARY_PATH, headers=outsider_headers,
        params={"period": period, "org_id": owner["memberships"][0]["org_id"]},
    )
    assert denied.status_code == 404
    assert denied.json()["code"] == "ORG_NOT_FOUND"

    invalid = mt_client.get(USAGE_PATH, headers=owner_headers, params={"category": "production"})
    assert invalid.status_code == 422
    assert invalid.json()["code"] == "USAGE_CATEGORY_INVALID"


def test_http_empty_and_missing_model_have_null_reasons(mt_client, monkeypatch):
    monkeypatch.setenv("MARGUERITE_EMAIL_VERIFICATION_REQUIRED", "false")
    account = _register(mt_client, "usage-http-empty@example.invalid")
    headers = _bearer(mt_client, account)
    at, period = _now_pair()

    empty = mt_client.get(SUMMARY_PATH, headers=headers, params={"period": period})
    assert empty.status_code == 200, empty.text
    payload = empty.json()
    assert payload["totals"] is None
    assert payload["totals_reason"] == "no_matching_usage_events"
    assert payload["categories"] == [] and payload["models"] == []

    _consume(mt_client, account, "http-missing-model", 10, {}, at)
    response = mt_client.get(
        USAGE_PATH, headers=headers, params={"period": period, "model_status": "missing"},
    )
    assert response.status_code == 200, response.text
    event = response.json()["events"][0]
    assert event["model"] is None
    assert event["model_status"] == "missing"
    assert event["model_reason"] == "model_not_reported"
    assert event["category"] == "unclassified"
    assert event["category_reason"] == "missing_business_context"
    assert event["amount_minor"] is None and event["credits"] is None
    assert event["pricing_status"] == "missing_model"
    assert event["pricing_reason"] == "missing_model_price_unknown"
    assert "model" in event["missing_fields"] and "amount_minor" in event["missing_fields"]
