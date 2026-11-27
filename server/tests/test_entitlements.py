"""档位权益编排（2026-11-14）：设备上限 / 重置卡周期 / 群体发卡 / 充值送。

这些用例锁定的是「后台可以按档位与人群配置权益」这一层：
  · 档位字段落库并回读一致，未知周期被拒；
  · 周期发卡按周期幂等，重复调用不产生第二批；
  · 群体发卡先预览后发放，明文只返回一次、库里只有摘要；
  · 充值送按单笔金额命中一次，幂等键重复提交不重复赠送。
"""
from __future__ import annotations

import os
from contextlib import closing

from app.db import connect
from app.multitenant.payments import SandboxProvider
from app.multitenant.util import now_ms

PASSWORD = "correct horse battery"


def _register(client, email: str):
    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    response = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": "Entitlements Org",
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


def test_plan_entitlement_fields_persist_and_reject_unknown_period(client, auth_headers):
    data = _set_plan(
        client, auth_headers, monthly_stars=120, monthly_reset_cards=3,
        max_devices=4, device_limit_policy="evict_oldest",
        reset_card_period="quarter", reset_card_interval=2, quota_period="week",
    )
    assert data["max_devices"] == 4
    assert data["reset_card_period"] == "quarter"
    assert data["reset_card_interval"] == 2
    assert data["device_limit_policy"] == "evict_oldest"
    assert data["quota_period"] == "week"

    listed = client.get("/api/admin/billing/plans", headers=auth_headers)
    assert listed.status_code == 200, listed.text
    plan = next(item for item in listed.json() if item["code"] == "cloud_starter")
    assert plan["max_devices"] == 4
    assert plan["reset_card_period"] == "quarter"
    assert plan["reset_card_interval"] == 2
    assert plan["device_limit_policy"] == "evict_oldest"
    assert plan["quota_period"] == "week"

    # 自然日 / 自然周 / 滑动窗口都是合法配置，未知值才拒绝。
    for period in ("day", "week", "rolling"):
        ok = client.put("/api/admin/billing/plans/cloud_starter", headers=auth_headers, json={
            "price_minor": 1000, "active": True, "reset_card_period": period,
            "reset_card_interval": 7 if period == "rolling" else 1,
        })
        assert ok.status_code == 200, ok.text
        assert ok.json()["reset_card_period"] == period

    rejected = client.put("/api/admin/billing/plans/cloud_starter", headers=auth_headers, json={
        "price_minor": 1000, "active": True, "reset_card_period": "hour",
    })
    assert rejected.status_code == 422, rejected.text


def test_period_grant_is_idempotent_and_period_scoped(client, auth_headers):
    _user_id, org_id, csrf = _register(client, "period@example.invalid")
    _set_plan(client, auth_headers, monthly_reset_cards=2, reset_card_period="day")
    _buy_plan(client, org_id, csrf, "period-order")
    today = now_ms()

    # 购买套餐时已经发放了本周期重置卡：周期任务不补发第二批。
    first = client.post(
        "/api/admin/billing/plans/cloud_starter/grant-period-cards",
        headers=auth_headers, json={"dry_run": False, "at_ms": today},
    )
    assert first.status_code == 200, first.text
    body = first.json()
    assert body["orgs"] == 1
    assert body["cards"] == 0
    assert body["results"][0]["duplicate"] is True
    assert body["results"][0]["skipped"] == "already_granted_by_order"

    # 进入下一个自然日周期后发放 2 张；同一周期再调不重复。
    tomorrow = today + 86_400_000
    second = client.post(
        "/api/admin/billing/plans/cloud_starter/grant-period-cards",
        headers=auth_headers, json={"dry_run": False, "at_ms": tomorrow},
    )
    assert second.status_code == 200, second.text
    assert second.json()["cards"] == 2
    assert second.json()["results"][0]["duplicate"] is False

    third = client.post(
        "/api/admin/billing/plans/cloud_starter/grant-period-cards",
        headers=auth_headers, json={"dry_run": False, "at_ms": tomorrow},
    )
    assert third.status_code == 200, third.text
    assert third.json()["cards"] == 0
    assert third.json()["results"][0]["duplicate"] is True

    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        rows = connection.execute(
            "SELECT COUNT(*) AS n FROM mt_reset_cards WHERE org_id=? AND source='plan-period'",
            (org_id,),
        ).fetchone()
    assert int(rows["n"]) == 2, "周期发卡必须只发一批"


def test_bulk_grant_previews_then_issues_once_without_plaintext_at_rest(client, auth_headers):
    _u1, org_one, _c1 = _register(client, "bulk-one@example.invalid")
    _u2, org_two, _c2 = _register(client, "bulk-two@example.invalid")

    dry = client.post("/api/admin/billing/reset-cards/bulk-grant", headers=auth_headers, json={
        "count": 3, "reason": "老用户补偿", "dry_run": True, "org_status": "active",
    })
    assert dry.status_code == 200, dry.text
    preview = dry.json()
    assert preview["dry_run"] is True
    assert preview["orgs"] == 2
    assert preview["cards"] == 6
    assert set(preview["org_ids"]) == {org_one, org_two}

    issued = client.post("/api/admin/billing/reset-cards/bulk-grant", headers=auth_headers, json={
        "count": 3, "reason": "老用户补偿", "dry_run": False, "org_status": "active",
    })
    assert issued.status_code == 200, issued.text
    batch = issued.json()
    assert batch["batch_id"]
    assert batch["orgs"] == 2 and batch["cards"] == 6
    codes = [card["code"] for group in batch["groups"] for card in group["cards"]]
    assert len(codes) == len(set(codes)) == 6, "明文口令必须唯一"

    with closing(connect(os.environ["DATABASE_URL"])) as connection:
        for code in codes:
            leaked = connection.execute(
                "SELECT 1 FROM mt_reset_cards WHERE code_hash=?", (code,),
            ).fetchone()
            assert leaked is None, "库里不得保存明文口令"
        stored = connection.execute(
            "SELECT COUNT(*) AS n FROM mt_reset_cards WHERE source='admin-bulk' AND source_id=?",
            (batch["batch_id"],),
        ).fetchone()
    assert int(stored["n"]) == 6


def test_recharge_bonus_grants_once_and_is_idempotent(client, auth_headers, monkeypatch):
    monkeypatch.setenv("MARGUERITE_RECHARGE_ENABLED", "1")
    _user_id, org_id, csrf = _register(client, "bonus@example.invalid")
    at = now_ms()
    rule = client.post("/api/admin/billing/recharge-bonuses", headers=auth_headers, json={
        "name": "首充满 ¥20 送 50 星辰 + 1 张重置卡",
        "min_amount_minor": 2000, "bonus_stars": 50, "bonus_cards": 1,
        "starts_at_ms": at - 60_000, "ends_at_ms": at + 3_600_000,
        "active": True, "priority": 10,
    })
    assert rule.status_code == 201, rule.text

    paid = client.post(f"/api/v1/orgs/{org_id}/recharge", headers=csrf, json={
        "amount_minor": 2000, "idempotency_key": "bonus-recharge-1",
    })
    assert paid.status_code == 201, paid.text
    bonus = paid.json()["bonus"]
    assert bonus["rule"] == "首充满 ¥20 送 50 星辰 + 1 张重置卡"
    assert bonus["stars"] == 50 and bonus["cards"] == 1
    assert bonus["stacked"] is False and len(bonus["rules"]) == 1
    again = client.post(f"/api/v1/orgs/{org_id}/recharge", headers=csrf, json={
        "amount_minor": 2000, "idempotency_key": "bonus-recharge-1",
    })
    assert again.status_code == 201, again.text
    assert again.json()["duplicate"] is True
    assert again.json()["bonus"]["stars"] == 0 and again.json()["bonus"]["cards"] == 0

    rewards = client.get(f"/api/v1/orgs/{org_id}/rewards", headers=csrf)
    assert rewards.status_code == 200, rewards.text
    data = rewards.json()
    assert data["star_balance"] == 50
    assert len([card for card in data["cards"] if card["status"] == "issued"]) == 1

    public = client.get("/api/recharge-bonuses")
    assert public.status_code == 200, public.text
    assert [row["min_amount_minor"] for row in public.json()] == [2000]
