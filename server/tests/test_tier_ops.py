"""档位级运营能力（2026-11-14 扩展）：周期发卡、群体发卡批次、充值送叠加。

锁定的事实：
  · 自然日/自然周/滑动窗口 + 间隔由档位配置决定，同一周期幂等；
  · 群体发卡落批次与逐组织项目，幂等键收敛重复提交，失败项目可重试；
  · 充值送支持叠加与单用户上限，每次命中都有兑换记录。
"""
from __future__ import annotations

import os
from contextlib import closing

from app import rewards
from app.db import connect
from app.errors import ApiError
from app.multitenant.payments import SandboxProvider
from app.multitenant.util import now_ms

PASSWORD = "correct horse battery"


def _register(client, email: str):
    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    response = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": "Tier Ops Org",
        "device_name": "pytest", "agreements": agreements,
    })
    assert response.status_code == 201, response.text
    data = response.json()
    return data["user"]["id"], data["memberships"][0]["org_id"], {"X-CSRF-Token": data["csrf_token"]}


def _set_plan(client, auth_headers, **fields):
    payload = {"price_minor": 1000, "active": True}
    payload.update(fields)
    response = client.put("/api/admin/billing/plans/cloud_starter", headers=auth_headers, json=payload)
    assert response.status_code == 200, response.text
    return response.json()


def _buy_plan(client, org_id: str, csrf: dict, key: str):
    order = client.post(
        f"/api/v1/orgs/{org_id}/orders",
        headers={**csrf, "Idempotency-Key": key},
        json={"plan_code": "cloud_starter", "provider": "sandbox"},
    )
    assert order.status_code == 201, order.text
    headers, body = SandboxProvider("marguerite-sandbox-only").callback(order.json(), key + "-paid", "paid")
    paid = client.post("/api/v1/payments/sandbox/callback", content=body, headers=headers)
    assert paid.status_code == 200, paid.text


def test_period_grant_supports_interval_and_rolling_window(client, auth_headers):
    from app.rewards import period_bounds_for

    _uid, org_id, csrf = _register(client, "rolling@example.invalid")
    _set_plan(client, auth_headers, monthly_reset_cards=1, reset_card_period="rolling",
              reset_card_interval=7)
    _buy_plan(client, org_id, csrf, "rolling-order")
    at = now_ms()

    # 购买已发本窗口的卡，周期任务不补发；同时回传真实锚点与间隔。
    first = client.post(
        "/api/admin/billing/plans/cloud_starter/grant-period-cards",
        headers=auth_headers, json={"dry_run": False, "at_ms": at},
    )
    assert first.status_code == 200, first.text
    assert first.json()["cards"] == 0
    assert first.json()["results"][0]["period"] == "rolling"
    assert first.json()["results"][0]["interval"] == 7
    assert first.json()["results"][0]["skipped"] == "already_granted_by_order"
    anchor = int(first.json()["results"][0]["anchor_ms"])
    assert 0 < anchor <= at

    next_at = anchor + 7 * 86_400_000 + 3_600_000
    next_window = client.post(
        "/api/admin/billing/plans/cloud_starter/grant-period-cards",
        headers=auth_headers, json={"dry_run": False, "at_ms": next_at},
    )
    assert next_window.status_code == 200, next_window.text
    assert next_window.json()["cards"] == 1
    assert next_window.json()["results"][0]["period_key"] != first.json()["results"][0]["period_key"]

    replay = client.post(
        "/api/admin/billing/plans/cloud_starter/grant-period-cards",
        headers=auth_headers, json={"dry_run": False, "at_ms": next_at + 3_600_000},
    )
    assert replay.status_code == 200, replay.text
    assert replay.json()["cards"] == 0, "同一滑动窗口内不得重复发卡"
    assert replay.json()["results"][0]["duplicate"] is True

    # 自然日 + 间隔 2：窗口内重复调用不发，跨窗口才发。
    _set_plan(client, auth_headers, monthly_reset_cards=1, reset_card_period="day",
              reset_card_interval=2)
    day_at = at + 10 * 86_400_000
    start, end = period_bounds_for("day", day_at, 2)
    assert start > at, "选定的未来窗口必须晚于购买时间，避免被首单发卡去重"
    day_a = client.post(
        "/api/admin/billing/plans/cloud_starter/grant-period-cards",
        headers=auth_headers, json={"dry_run": False, "at_ms": start + 3_600_000},
    )
    day_b = client.post(
        "/api/admin/billing/plans/cloud_starter/grant-period-cards",
        headers=auth_headers, json={"dry_run": False, "at_ms": start + 3_600_000},
    )
    assert day_a.json()["cards"] == 1
    assert day_b.json()["cards"] == 0, "间隔 2 天的自然日周期，窗口内不得重复发"
    day_c = client.post(
        "/api/admin/billing/plans/cloud_starter/grant-period-cards",
        headers=auth_headers, json={"dry_run": False, "at_ms": end + 3_600_000},
    )
    assert day_c.json()["cards"] == 1, "跨入下一个窗口后应再次发放"

    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        rows = connection.execute(
            "SELECT COUNT(*) AS n FROM mt_reset_cards WHERE org_id=? AND source='plan-period'",
            (org_id,),
        ).fetchone()
    assert int(rows["n"]) == 3


def test_period_bounds_match_interval_and_rolling_windows():
    from datetime import datetime, timedelta, timezone

    from app.rewards import period_bounds_for, plan_period_key

    tz = timezone(timedelta(hours=8))

    def ms(year, month, day, hour=0):
        return int(datetime(year, month, day, hour, tzinfo=tz).timestamp() * 1000)

    # 每 2 个月：1–2 月同窗口，3 月进入下一窗口。
    jan = period_bounds_for("month", ms(2026, 2, 15), 2)
    assert jan == (ms(2026, 1, 1), ms(2026, 3, 1))
    feb = period_bounds_for("month", ms(2026, 2, 28), 2)
    assert feb == jan, "同一 2 个月窗口内必须返回同一对边界"
    mar = period_bounds_for("month", ms(2026, 3, 1), 2)
    assert mar[0] == ms(2026, 3, 1)
    assert plan_period_key("month", ms(2026, 2, 15), 2) == plan_period_key("month", ms(2026, 2, 28), 2)
    assert plan_period_key("month", ms(2026, 2, 15), 2) != plan_period_key("month", ms(2026, 3, 1), 2)

    # 每 2 天的自然日窗口，边界严格相隔 48 小时。
    start, end = period_bounds_for("day", ms(2026, 5, 10, 12), 2)
    assert end - start == 2 * 86_400_000
    assert start <= ms(2026, 5, 10, 12) < end

    # 滑动窗口以锚点起算，第 7 天进入下一个窗口。
    anchor = ms(2026, 5, 1)
    first = period_bounds_for("rolling", anchor + 86_400_000, 7, anchor)
    second = period_bounds_for("rolling", anchor + 7 * 86_400_000, 7, anchor)
    assert first == (anchor, anchor + 7 * 86_400_000)
    assert second == (anchor + 7 * 86_400_000, anchor + 14 * 86_400_000)
    assert period_bounds_for("none", anchor) is None
    assert period_bounds_for("once", anchor) == (0, None)


def test_admin_entitlements_console_is_served_with_new_controls(client):
    login = client.post("/api/admin/login", json={"password": "test-password"})
    assert login.status_code == 200, login.text
    pending = login.json()
    verified = client.post(
        "/api/admin/login/key", json={"key": client.app.state.test_admin_key},
        headers={"X-Admin-CSRF": pending["csrf_token"]},
    )
    assert verified.status_code == 200, verified.text
    page = client.get("/admin/")
    assert page.status_code == 200, page.text
    script = client.get("/admin/admin.js")
    assert script.status_code == 200, script.text
    body = script.text
    for marker in ("data-ent-interval", "data-ent-quota", "data-ent-policy",
                   "data-grant-retry", "data-bonus-redemptions", "ent-run-due",
                   "per_user_limit", "stackable"):
        assert marker in body, f"后台页面缺少 {marker}"


def test_plan_period_none_really_disables_card_grants(client, auth_headers):
    _uid, org_id, csrf = _register(client, "period-none@example.invalid")
    _set_plan(client, auth_headers, monthly_reset_cards=3, reset_card_period="none")
    _buy_plan(client, org_id, csrf, "period-none-order")

    account = client.get(f"/api/v1/orgs/{org_id}/rewards", headers=csrf)
    assert account.status_code == 200, account.text
    assert [card for card in account.json()["cards"] if card["status"] == "issued"] == []

    grant = client.post(
        "/api/admin/billing/plans/cloud_starter/grant-period-cards",
        headers=auth_headers, json={"dry_run": False},
    )
    assert grant.status_code == 200, grant.text
    assert grant.json()["cards"] == 0
    assert grant.json()["results"][0]["skipped"] == "period_none"


def test_bulk_grant_is_idempotent_recorded_and_retryable(client, auth_headers, monkeypatch):
    _u1, org_one, _c1 = _register(client, "tier-bulk-one@example.invalid")
    _u2, org_two, _c2 = _register(client, "tier-bulk-two@example.invalid")

    payload = {
        "count": 1, "reason": "运营补偿", "dry_run": False, "org_status": "active",
        "idempotency_key": "bulk-tier-ops-1",
    }
    first = client.post("/api/admin/billing/reset-cards/bulk-grant", headers=auth_headers, json=payload)
    assert first.status_code == 200, first.text
    body = first.json()
    assert body["batch_id"] and body["orgs"] == 2 and body["cards"] == 2
    assert body["status"] == "completed"

    replay = client.post("/api/admin/billing/reset-cards/bulk-grant", headers=auth_headers, json=payload)
    assert replay.status_code == 200, replay.text
    assert replay.json()["duplicate"] is True
    assert replay.json()["batch_id"] == body["batch_id"]

    listed = client.get("/api/admin/billing/reset-cards/grants", headers=auth_headers)
    assert listed.status_code == 200, listed.text
    assert any(item["batch_id"] == body["batch_id"] for item in listed.json())
    detail = client.get(
        f"/api/admin/billing/reset-cards/grants/{body['batch_id']}", headers=auth_headers,
    )
    assert detail.status_code == 200, detail.text
    assert len(detail.json()["items"]) == 2
    assert all(item["status"] == "issued" for item in detail.json()["items"])

    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        stored = connection.execute(
            "SELECT COUNT(*) AS n FROM mt_reset_cards WHERE source='admin-bulk' AND source_id=?",
            (body["batch_id"],),
        ).fetchone()
    assert int(stored["n"]) == 2, "幂等键重复提交不得产生第二批卡"

    # 第二个批次：让 org_two 单点失败，验证失败隔离与重试。
    original = rewards.issue_cards

    def flaky(connection, *, org_id, **kwargs):
        if org_id == org_two:
            raise ApiError(503, "BULK_TEST_FAIL", "模拟发卡失败")
        return original(connection, org_id=org_id, **kwargs)

    monkeypatch.setattr(rewards, "issue_cards", flaky)
    partial = client.post("/api/admin/billing/reset-cards/bulk-grant", headers=auth_headers, json={
        "count": 1, "reason": "失败隔离", "dry_run": False, "org_status": "active",
        "idempotency_key": "bulk-tier-ops-2",
    })
    assert partial.status_code == 200, partial.text
    assert partial.json()["status"] == "partial"
    assert partial.json()["failed_orgs"] == 1
    assert partial.json()["orgs"] == 1

    failed_detail = client.get(
        f"/api/admin/billing/reset-cards/grants/{partial.json()['batch_id']}", headers=auth_headers,
    ).json()
    failed_item = next(item for item in failed_detail["items"] if item["org_id"] == org_two)
    assert failed_item["status"] == "failed"
    assert failed_item["error_code"] == "BULK_TEST_FAIL"

    monkeypatch.setattr(rewards, "issue_cards", original)
    retried = client.post(
        f"/api/admin/billing/reset-cards/grants/{partial.json()['batch_id']}/retry",
        headers=auth_headers,
    )
    assert retried.status_code == 200, retried.text
    assert retried.json()["retried_orgs"] == 1
    assert retried.json()["cards"] == 1
    assert retried.json()["status"] == "completed"

    retried_detail = client.get(
        f"/api/admin/billing/reset-cards/grants/{partial.json()['batch_id']}", headers=auth_headers,
    ).json()
    assert all(item["status"] == "issued" for item in retried_detail["items"])
    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        total = connection.execute(
            "SELECT COUNT(*) AS n FROM mt_reset_cards WHERE source='admin-bulk' AND source_id=?",
            (partial.json()["batch_id"],),
        ).fetchone()
    assert int(total["n"]) == 2


def test_recharge_bonus_stacks_and_respects_per_user_limit(client, auth_headers, monkeypatch):
    monkeypatch.setenv("MARGUERITE_RECHARGE_ENABLED", "1")
    _uid, org_id, csrf = _register(client, "bonus-stack@example.invalid")
    at = now_ms()

    def create(**fields):
        payload = {
            "name": fields.pop("name"), "min_amount_minor": fields.pop("min_amount_minor"),
            "bonus_stars": fields.pop("bonus_stars", 0), "bonus_cards": fields.pop("bonus_cards", 0),
            "starts_at_ms": at - 60_000, "ends_at_ms": at + 3_600_000,
            "active": True, "priority": 0,
        }
        payload.update(fields)
        response = client.post("/api/admin/billing/recharge-bonuses", headers=auth_headers, json=payload)
        assert response.status_code == 201, response.text
        return response.json()

    stars_rule = create(name="满 10 送 10 星辰", min_amount_minor=1000, bonus_stars=10,
                        stackable=True, per_user_limit=2)
    cards_rule = create(name="满 20 送 1 卡", min_amount_minor=2000, bonus_cards=1,
                        stackable=True)
    create(name="满 30 送 100 星辰（不叠加）", min_amount_minor=3000, bonus_stars=100,
           stackable=False, priority=100)

    def recharge(key: str, amount: int):
        response = client.post(f"/api/v1/orgs/{org_id}/recharge", headers=csrf, json={
            "amount_minor": amount, "idempotency_key": key,
        })
        assert response.status_code == 201, response.text
        return response.json()["bonus"]

    first = recharge("stack-1", 2000)
    assert first["stacked"] is True and first["stars"] == 10 and first["cards"] == 1

    second = recharge("stack-2", 2000)
    assert second["stars"] == 10 and second["cards"] == 1

    third = recharge("stack-3", 2000)
    assert third["stars"] == 0, "单用户上限 2 次后不再送星辰"
    assert third["cards"] == 1, "无上限的叠加规则继续生效"

    big = recharge("stack-4", 3000)
    assert big["stars"] == 100 and big["cards"] == 0, "不叠加时只取门槛最高的一条"

    redemptions = client.get(
        f"/api/admin/billing/recharge-bonuses/{stars_rule['id']}/redemptions",
        headers=auth_headers,
    )
    assert redemptions.status_code == 200, redemptions.text
    assert len(redemptions.json()) == 2

    blocked = client.delete(
        f"/api/admin/billing/recharge-bonuses/{cards_rule['id']}", headers=auth_headers,
    )
    assert blocked.status_code == 409
    assert blocked.json()["code"] == "BONUS_HAS_REDEMPTIONS"

    offline = client.post(
        f"/api/admin/billing/recharge-bonuses/{cards_rule['id']}/active",
        headers=auth_headers, json={"active": False},
    )
    assert offline.status_code == 200, offline.text
    assert offline.json()["active"] is False


def test_run_due_period_cards_is_idempotent(client, auth_headers):
    _uid, org_id, csrf = _register(client, "due@example.invalid")
    _set_plan(client, auth_headers, monthly_reset_cards=1, reset_card_period="month")
    _buy_plan(client, org_id, csrf, "due-order")
    at = now_ms()

    # 购买月已发卡：本轮不补发。
    first = client.post("/api/admin/billing/period-cards/run-due", headers=auth_headers)
    assert first.status_code == 200, first.text
    assert first.json()["cards"] == 0
    plan_row = next(item for item in first.json()["plans"] if item["plan_code"] == "cloud_starter")
    assert plan_row["duplicates"] >= 1

    # 跨到下一个自然月后补发一次；同一时间重复执行不重复。
    next_month = at + 32 * 86_400_000
    second = client.post(
        f"/api/admin/billing/period-cards/run-due?at_ms={next_month}", headers=auth_headers,
    )
    assert second.status_code == 200, second.text
    assert second.json()["cards"] >= 1

    third = client.post(
        f"/api/admin/billing/period-cards/run-due?at_ms={next_month}", headers=auth_headers,
    )
    assert third.status_code == 200, third.text
    assert third.json()["cards"] == 0
    plan_row = next(item for item in third.json()["plans"] if item["plan_code"] == "cloud_starter")
    assert plan_row["duplicates"] >= 1
