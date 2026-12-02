"""财务 API 骨架（A3）的契约测试：9 个路由的诚实口径。

覆盖红线（数据模型 §4 API 草图 + account_api 风格）：
1. 未登录 → 401 UNAUTHORIZED，不返回 200 + 空数据；
2. credit-balance / credit-ledger 真读 mt_credit_accounts / mt_credit_ledger：
   无数据 → items: [] 且不返回汇总字段（不用 0 冒充）；有数据 → 原样返回，
   消耗类流水带 billing_snapshot 六字段；
3. share-details / settlements / reconciliations / dashboard：支撑表属
   阶段 2–3 未建 → 状态「未接通」+ 原因，不返回 0、不放假记录；
4. credit-orders / payments/callback：支付未接通 → 501 诚实拒绝，
   不创建订单、不收款；payouts 按设计稿 §4 第 7 条 → 422 实名信息待补；
5. 只读：GET 不写账（行数前后一致）；写入口的形状校验先行（422），
   敏感字段（完整卡号等）直接拒绝；
6. 归属：只返回当前登录主体所属组织的数据。
"""
from __future__ import annotations

import json
from contextlib import closing

from app.db import connect
from app.ecosystem.service import current_agreements
from app.multitenant.auth import AuthService
from app.multitenant.db import Database
from app.multitenant.util import now_ms

PASSWORD = "test-password-123"
BALANCE_PATH = "/api/v1/finance/credit-balance"
LEDGER_PATH = "/api/v1/finance/credit-ledger"


def _conn(client):
    return closing(connect(client.app.state.settings.database_url))


def _agreements(client) -> list[dict]:
    with _conn(client) as connection:
        return [
            {"code": item["code"], "version": item["version"]}
            for item in current_agreements(connection, "register")
        ]


def _register(client, email: str, org_name: str) -> dict:
    database = client.app.state.gateway_db or Database(client.app.state.settings.database_url)
    service = AuthService(
        database,
        privacy_salt=client.app.state.settings.privacy_salt,
        mail_mode="sandbox",
    )
    return service.register(
        email=email,
        password=PASSWORD,
        org_name=org_name,
        device_name="pytest",
        client_ip="127.0.0.1",
        base_url="http://127.0.0.1",
        agreements=_agreements(client),
    )


def _bearer(account: dict) -> dict[str, str]:
    # Bearer 会话不受 CSRF 约束（与 writable_identity 的仓库惯例一致）。
    return {"Authorization": f"Bearer {account['session']['access_token']}"}


def _count_rows(client, table: str) -> int:
    with _conn(client) as connection:
        row = connection.execute(f"SELECT COUNT(*) AS n FROM {table}").fetchone()
    return int(row["n"])


# ---------------------------------------------------------------------------
# 3. GET /finance/credit-balance
# ---------------------------------------------------------------------------


def test_credit_balance_requires_session(client):
    response = client.get(BALANCE_PATH)
    assert response.status_code == 401, response.text
    assert response.json()["code"] == "UNAUTHORIZED"


def test_credit_balance_empty_without_account(client):
    account = _register(client, "fin-bal-empty@example.invalid", "Finance Balance Empty")
    response = client.get(BALANCE_PATH, headers=_bearer(account))
    assert response.status_code == 200, response.text
    # 没有账户：items 为空，不返回 balance / currency 等汇总字段（不补 0）。
    assert response.json() == {"items": []}


def test_credit_balance_returns_account_fields(client):
    account = _register(client, "fin-bal-full@example.invalid", "Finance Balance Full")
    org_id = account["org"]["id"]
    user_id = account["user"]["id"]
    at = now_ms()
    with _conn(client) as connection:
        connection.execute(
            """INSERT INTO mt_credit_accounts
               (org_id,balance,frozen,total_recharged,total_consumed,
                total_refunded,total_granted,version,currency,created_at_ms,updated_at_ms)
               VALUES(?,?,?,?,?,?,?,?,?,?,?)""",
            (org_id, 1350, 0, 2000, 650, 0, 0, 2, "CNY", at, at),
        )
        connection.commit()
    response = client.get(BALANCE_PATH, headers=_bearer(account))
    assert response.status_code == 200, response.text
    items = response.json()["items"]
    assert len(items) == 1
    item = items[0]
    assert item["org_id"] == org_id
    assert item["balance"] == 1350
    assert item["frozen"] == 0
    assert item["total_recharged"] == 2000
    assert item["total_consumed"] == 650
    assert item["currency"] == "CNY"
    _ = user_id


def test_credit_balance_only_exposes_own_orgs(client):
    account = _register(client, "fin-bal-own@example.invalid", "Finance Own Org")
    other = _register(client, "fin-bal-other@example.invalid", "Finance Other Org")
    other_org = other["org"]["id"]
    at = now_ms()
    with _conn(client) as connection:
        connection.execute(
            """INSERT INTO mt_credit_accounts
               (org_id,balance,frozen,total_recharged,total_consumed,
                total_refunded,total_granted,version,currency,created_at_ms,updated_at_ms)
               VALUES(?,?,?,?,?,?,?,?,?,?,?)""",
            (other_org, 77, 0, 77, 0, 0, 0, 1, "CNY", at, at),
        )
        connection.commit()
    response = client.get(BALANCE_PATH, headers=_bearer(account))
    assert response.status_code == 200, response.text
    # 自己的组织没有账户 → 空；别人的 77 积分不可见（跨主体天然不可达）。
    assert response.json() == {"items": []}


# ---------------------------------------------------------------------------
# 4. GET /finance/credit-ledger
# ---------------------------------------------------------------------------


def _write_ledger_rows(client, account, rows: list[dict]) -> None:
    """经 finance_ledger 写真实流水（充值 + 消耗），保证字段口径与账本一致。"""
    from app import finance_ledger

    org_id = account["org"]["id"]
    user_id = account["user"]["id"]
    with _conn(client) as connection:
        for row in rows:
            if row["kind"] == "recharge":
                finance_ledger.record_manual_recharge(
                    connection, org_id=org_id, user_id=user_id,
                    points=row["points"], amount_minor=row["amount_minor"],
                    business_id=row["business_id"], commit=False,
                )
            else:
                finance_ledger.consume_points(
                    connection, org_id=org_id, user_id=user_id,
                    task_id=row["task_id"], points=row["points"],
                    billing_snapshot=row.get("billing_snapshot"), commit=False,
                )
        connection.commit()


def test_credit_ledger_requires_session(client):
    response = client.get(LEDGER_PATH)
    assert response.status_code == 401, response.text
    assert response.json()["code"] == "UNAUTHORIZED"


def test_credit_ledger_empty_without_rows(client):
    account = _register(client, "fin-ledger-empty@example.invalid", "Finance Ledger Empty")
    response = client.get(LEDGER_PATH, headers=_bearer(account))
    assert response.status_code == 200, response.text
    payload = response.json()
    assert payload["items"] == []
    assert payload["next_cursor"] is None


def test_credit_ledger_rows_and_billing_snapshot(client):
    account = _register(client, "fin-ledger-rows@example.invalid", "Finance Ledger Rows")
    _write_ledger_rows(client, account, [
        {"kind": "recharge", "points": 2000, "amount_minor": 4000, "business_id": "sbx-ord-1"},
        {
            # task_id 进幂等键段，键段内不许含 ':'（make_idempotency_key），
            # 真实 relay 调用方传去掉 ``relay:`` 前缀的 request 部分。
            "kind": "consume", "task_id": "req-abc", "points": 3,
            "billing_snapshot": {
                "model": "deepseek-flash",
                "input_tokens": 8000,
                "output_tokens": 3000,
                "period_factor_bp": 10000,
                "points_charged": 3,
                "pricing_version": "2026-11-30",
            },
        },
    ])
    response = client.get(LEDGER_PATH, headers=_bearer(account))
    assert response.status_code == 200, response.text
    items = response.json()["items"]
    assert len(items) == 2
    # 倒序：消耗在前（created_at_ms 更大）。
    consume = items[0]
    recharge = items[1]
    assert consume["kind"] == "consume"
    assert consume["delta"] == -3
    assert consume["balance_after"] == 1997
    assert consume["task_id"] == "req-abc"
    assert "order_id" not in consume  # 消耗流水没有订单号：如实省略
    snapshot = consume["billing_snapshot"]
    assert snapshot == {
        "model": "deepseek-flash",
        "input_tokens": 8000,
        "output_tokens": 3000,
        "period_factor_bp": 10000,
        "points_charged": 3,
        "pricing_version": "2026-11-30",
    }
    assert recharge["kind"] == "recharge"
    assert recharge["delta"] == 2000
    assert recharge["order_id"] == "sbx-ord-1"
    assert "billing_snapshot" not in recharge  # 非消耗流水不带快照


def test_credit_ledger_pagination_and_kind_filter(client):
    account = _register(client, "fin-ledger-page@example.invalid", "Finance Ledger Page")
    rows = [{"kind": "recharge", "points": 100, "amount_minor": 200, "business_id": f"sbx-{i}"}
            for i in range(3)]
    rows.append({
        "kind": "consume", "task_id": "req-1", "points": 5,
        "billing_snapshot": {"model": "deepseek-flash", "points_charged": 5,
                             "pricing_version": "2026-11-30"},
    })
    _write_ledger_rows(client, account, rows)
    # kind 过滤：只看消耗。
    response = client.get(
        f"{LEDGER_PATH}?kind=consume&limit=10", headers=_bearer(account)
    )
    items = response.json()["items"]
    assert [item["kind"] for item in items] == ["consume"]
    # 分页：limit=2 → 第一页 2 行 + next_cursor，第二页拿剩余 2 行。
    first = client.get(f"{LEDGER_PATH}?limit=2", headers=_bearer(account)).json()
    assert len(first["items"]) == 2
    assert first["next_cursor"] is not None
    second = client.get(
        f"{LEDGER_PATH}?limit=2&cursor={first['next_cursor']}",
        headers=_bearer(account),
    ).json()
    assert len(second["items"]) == 2
    assert second["next_cursor"] is None
    # 游标无效 → 422（与 account/orders 同口径）。
    bad = client.get(f"{LEDGER_PATH}?cursor=not-a-cursor", headers=_bearer(account))
    assert bad.status_code == 422
    assert bad.json()["code"] == "CURSOR_INVALID"
    # kind 非法 → 422。
    bad_kind = client.get(f"{LEDGER_PATH}?kind=whatever", headers=_bearer(account))
    assert bad_kind.status_code == 422


def test_credit_ledger_is_read_only(client):
    account = _register(client, "fin-ledger-ro@example.invalid", "Finance Ledger RO")
    _write_ledger_rows(client, account, [
        {"kind": "recharge", "points": 10, "amount_minor": 20, "business_id": "sbx-ro-1"},
    ])
    before = _count_rows(client, "mt_credit_ledger")
    for _ in range(3):
        client.get(LEDGER_PATH, headers=_bearer(account))
        client.get(f"{LEDGER_PATH}?kind=recharge", headers=_bearer(account))
    after = _count_rows(client, "mt_credit_ledger")
    assert before == after == 1  # 只读：翻页 / 过滤不写账


# ---------------------------------------------------------------------------
# 5/6/8/9. 阶段 2–3 的只读骨架：诚实「未接通」
# ---------------------------------------------------------------------------


def test_share_details_not_connected(client):
    account = _register(client, "fin-share@example.invalid", "Finance Share Org")
    response = client.get("/api/v1/finance/share-details", headers=_bearer(account))
    assert response.status_code == 200, response.text
    payload = response.json()
    assert payload["items"] == []
    assert payload["status"] == "未接通"
    assert "mt_revenue_share_details" in payload["reason"]
    assert "阶段 3" in payload["reason"]


def test_settlements_not_connected(client):
    account = _register(client, "fin-settle@example.invalid", "Finance Settle Org")
    response = client.get("/api/v1/finance/settlements", headers=_bearer(account))
    assert response.status_code == 200, response.text
    payload = response.json()
    assert payload["items"] == []
    assert payload["status"] == "未接通"
    assert "mt_settlements" in payload["reason"]


def test_reconciliations_not_connected(client):
    account = _register(client, "fin-recon@example.invalid", "Finance Recon Org")
    response = client.get(
        "/api/v1/finance/reconciliations?provider=wechat&recon_date=2026-11-30",
        headers=_bearer(account),
    )
    assert response.status_code == 200, response.text
    payload = response.json()
    assert payload["items"] == []
    assert payload["status"] == "未接通"
    assert "mt_reconciliations" in payload["reason"]


def test_dashboard_not_connected_lists_fields(client):
    account = _register(client, "fin-dash@example.invalid", "Finance Dash Org")
    response = client.get("/api/v1/finance/dashboard", headers=_bearer(account))
    assert response.status_code == 200, response.text
    payload = response.json()
    assert payload["status"] == "未接通"
    # 六个口径逐字段列出「接口未返回该字段」的名单，不补 0、不放假数字。
    assert set(payload["fields_unavailable"]) == {
        "recharge_minor", "subscription_minor", "share_platform_minor",
        "creator_payable_minor", "upstream_cost_minor", "pending_settlements",
    }
    body = json.dumps(payload, ensure_ascii=False)
    for banned in ("recharge_minor\": 0", "subscription_minor\": 0"):
        assert banned not in body


# ---------------------------------------------------------------------------
# 1. POST /finance/credit-orders —— 形状校验 + 501 诚实拒绝
# ---------------------------------------------------------------------------


def test_credit_orders_requires_session(client):
    response = client.post("/api/v1/finance/credit-orders", json={})
    assert response.status_code == 401, response.text


def test_credit_orders_valid_payload_refused_honestly(client):
    account = _register(client, "fin-order@example.invalid", "Finance Order Org")
    response = client.post(
        "/api/v1/finance/credit-orders",
        json={"points": 2000, "provider": "sandbox", "idempotency_key": "fin-key-1"},
        headers=_bearer(account),
    )
    assert response.status_code == 501, response.text
    payload = response.json()
    assert payload["ok"] is False
    assert payload["code"] == "FINANCE_PAYMENT_NOT_CONNECTED"
    # 不创建任何订单（阶段 2 的表本就不存在；绝不出现假订单号）。
    with _conn(client) as connection:
        tables = {
            row["name"]
            for row in connection.execute(
                "SELECT name FROM sqlite_master WHERE type='table'"
            ).fetchall()
        }
    assert "mt_credit_orders" not in tables


def test_credit_orders_shape_validation(client):
    account = _register(client, "fin-order-bad@example.invalid", "Finance Order Bad")
    url = "/api/v1/finance/credit-orders"
    # points 非正整数 → 422。
    bad_points = client.post(
        url, json={"points": 0, "provider": "sandbox", "idempotency_key": "k"},
        headers=_bearer(account),
    )
    assert bad_points.status_code == 422
    assert bad_points.json()["code"] == "FINANCE_POINTS_INVALID"
    # provider 非法 → 422。
    bad_provider = client.post(
        url, json={"points": 10, "provider": "paypal", "idempotency_key": "k"},
        headers=_bearer(account),
    )
    assert bad_provider.status_code == 422
    # 幂等键缺失 / 含 ':' → 422。
    no_key = client.post(
        url, json={"points": 10, "provider": "sandbox"},
        headers=_bearer(account),
    )
    assert no_key.status_code == 422
    colon_key = client.post(
        url, json={"points": 10, "provider": "sandbox", "idempotency_key": "a:b"},
        headers=_bearer(account),
    )
    assert colon_key.status_code == 422


# ---------------------------------------------------------------------------
# 2. POST /finance/payments/callback —— 无渠道，一律不受理
# ---------------------------------------------------------------------------


def test_payments_callback_refused_without_channel(client):
    response = client.post(
        "/api/v1/finance/payments/callback",
        json={"provider": "wechat", "event_id": "evt-1", "event_type": "paid",
              "provider_order_id": "po-1", "amount_minor": 4000},
    )
    assert response.status_code == 501, response.text
    payload = response.json()
    assert payload["ok"] is False
    assert payload["code"] == "FINANCE_PAYMENT_NOT_CONNECTED"
    # 绝不写回调事件、绝不入账。
    with _conn(client) as connection:
        row = connection.execute(
            "SELECT COUNT(*) AS n FROM mt_payment_events"
        ).fetchone()
    assert int(row["n"]) == 0


# ---------------------------------------------------------------------------
# 7. POST /finance/payouts —— 设计稿 §4 第 7 条：实名未认证 → 422
# ---------------------------------------------------------------------------


def test_payouts_requires_session(client):
    response = client.post("/api/v1/finance/payouts", json={})
    assert response.status_code == 401, response.text


def test_payouts_identity_pending(client):
    account = _register(client, "fin-payout@example.invalid", "Finance Payout Org")
    response = client.post(
        "/api/v1/finance/payouts",
        json={"amount_minor": 10000, "bank_name": "招商银行",
              "bank_account_last4": "1234"},
        headers=_bearer(account),
    )
    assert response.status_code == 422, response.text
    payload = response.json()
    assert payload["ok"] is False
    assert payload["code"] == "FINANCE_IDENTITY_PENDING"
    assert "实名信息待补" in payload["error"]


def test_payouts_shape_and_sensitive_fields(client):
    account = _register(client, "fin-payout-bad@example.invalid", "Finance Payout Bad")
    url = "/api/v1/finance/payouts"
    # 金额非正整数 → 422。
    bad_amount = client.post(
        url, json={"amount_minor": 0, "bank_name": "X", "bank_account_last4": "1234"},
        headers=_bearer(account),
    )
    assert bad_amount.status_code == 422
    # 后四位格式错 → 422。
    bad_last4 = client.post(
        url, json={"amount_minor": 100, "bank_name": "X", "bank_account_last4": "6222020201112223"},
        headers=_bearer(account),
    )
    assert bad_last4.status_code == 422
    assert bad_last4.json()["code"] == "FINANCE_BANK_ACCOUNT_LAST4_INVALID"
    # 传完整卡号 / 身份证号 / 支付密码 → 直接拒绝（永不入库）。
    sensitive = client.post(
        url,
        json={"amount_minor": 100, "bank_name": "X", "bank_account_last4": "1234",
              "id_number": "110101199001011234"},
        headers=_bearer(account),
    )
    assert sensitive.status_code == 422
    assert sensitive.json()["code"] == "FINANCE_SENSITIVE_FIELD_REJECTED"
