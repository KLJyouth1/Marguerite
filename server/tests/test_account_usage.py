"""`GET /api/v1/account/usage` 的契约测试。

覆盖的红线（与约定稿 docs/design/commerce-usage-api-contract-2026-11-30.md
形状 A 一致）：
1. 未登录 → 401 UNAUTHORIZED，不返回 200 + 空数据；
2. 没有当期账面行 → 200，`items == []`，且不返回 `totals` / 周期字段
   （不用 0 冒充“没有消费”；前端按约定显示“暂无用量记录”）；
3. 有当期账面行 → `totals` 只汇总 token 单元，`items` 逐行如实返回
   granted / consumed / remaining，周期字段取账面起止；
4. 过期周期行不计入当期；
5. 只读：GET 不写账（不触发 ensure_period 的授予、不新增 ledger 行）；
6. 只返回当前登录主体所属组织的数据，跨组织天然不可达；
7. 分项没有 `model` 字段：计量账本没有按模型拆分的用量，缺失就省略，
   不编造模型名。
8. 积分口径（P3）：有 token 账面行时另给 `credits` 块（按公布换算表
   输出口径折算：已用向上取整、额度与剩余向下取整；只含积分数字与
   单位，不含金额、价格、换算率、上游名）；没有 token 行时不返回
   `credits`；edg_cache 分项不带 `credits`。
"""
from __future__ import annotations

from contextlib import closing
from datetime import datetime, timedelta, timezone

import pytest

from app.db import connect
from app.ecosystem.service import current_agreements
from app.multitenant.auth import AuthService
from app.multitenant.db import Database
from app.multitenant.quota import period_bounds
from app.multitenant.util import now_ms

PASSWORD = "test-password-123"
USAGE_PATH = "/api/v1/account/usage"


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


def _expire_trial_balances(client, org_id: str) -> None:
    """把注册试用（bec1cb7f）写出的当期账面行置为过期，构造「无当期账面行」状态。

    账面行被 mt_quota_ledger 外键锚定（ON DELETE RESTRICT），而 ledger 是
    append-only 不可删改，所以不能 DELETE；schema CHECK 要求 period_end_ms >
    period_start_ms（001_init.sql），零长度周期非法——把 period_end_ms 收到
    period_start_ms + 1（1ms 周期，早已过去，永远不满足 period_start<=now<period_end）
    即可让 usage 端点如实走空账面分支。period_start_ms 不动，外键与唯一键都不受影响。
    """
    with _conn(client) as connection:
        connection.execute(
            "UPDATE mt_quota_balances SET period_end_ms=period_start_ms+1 WHERE org_id=?",
            (org_id,),
        )
        connection.commit()


def _session(result: dict) -> dict:
    return {"marguerite_mt_access": result["session"]["access_token"]}


def _current_period() -> tuple[int, int]:
    at = now_ms()
    return period_bounds("month", at)


def _insert_balance(
    client,
    org_id: str,
    unit: str,
    granted: int,
    consumed: int,
    start_ms: int,
    end_ms: int,
    updated_at_ms: int,
) -> None:
    # 注册试用可能已在同一 (org_id,unit,period_start_ms) 写过账面行（唯一键），
    # 且该行被 append-only ledger 外键锚定不可删：用 UPSERT 把账面改写成用例
    # 需要的状态（含周期止点），而不是撞 IntegrityError。
    with _conn(client) as connection:
        connection.execute(
            """INSERT INTO mt_quota_balances
            (org_id,unit,period_start_ms,period_end_ms,granted,consumed,
             soft_limit,hard_limit,overage_policy,updated_at_ms)
            VALUES(?,?,?,?,?,?,?,?,?,?)
            ON CONFLICT(org_id,unit,period_start_ms) DO UPDATE SET
             period_end_ms=excluded.period_end_ms,granted=excluded.granted,
             consumed=excluded.consumed,soft_limit=excluded.soft_limit,
             hard_limit=excluded.hard_limit,overage_policy=excluded.overage_policy,
             updated_at_ms=excluded.updated_at_ms""",
            (org_id, unit, start_ms, end_ms, granted, consumed,
             granted, granted, "reject", updated_at_ms),
        )
        connection.commit()


def _count_rows(client, table: str) -> int:
    with _conn(client) as connection:
        row = connection.execute(f"SELECT COUNT(*) AS n FROM {table}").fetchone()
    return int(row["n"])


def test_usage_requires_session(client):
    response = client.get(USAGE_PATH)
    assert response.status_code == 401, response.text
    assert response.json()["code"] == "UNAUTHORIZED"


def test_usage_empty_without_balances(client):
    account = _register(client, "usage-empty@example.invalid", "Usage Empty Org")
    _expire_trial_balances(client, account["org"]["id"])
    response = client.get(USAGE_PATH, cookies=_session(account))
    assert response.status_code == 200, response.text
    payload = response.json()
    assert payload["items"] == []
    # 没有账面行就不返回汇总与周期：不用 0 冒充。
    assert "totals" not in payload
    assert "credits" not in payload
    assert "period_start" not in payload
    assert "period_end" not in payload
    assert "resets_at" not in payload


def test_usage_returns_token_totals_and_items(client):
    account = _register(client, "usage-full@example.invalid", "Usage Full Org")
    org_id = account["org"]["id"]
    start_ms, end_ms = _current_period()
    at = now_ms()
    _insert_balance(client, org_id, "token", 1_000_000, 123_456, start_ms, end_ms, at)
    _insert_balance(client, org_id, "edg_cache", 5_000, 100, start_ms, end_ms, at)

    response = client.get(USAGE_PATH, cookies=_session(account))
    assert response.status_code == 200, response.text
    payload = response.json()

    # totals 只汇总 token 单元。
    assert payload["totals"] == {
        "used": 123_456,
        "limit": 1_000_000,
        "remaining": 876_544,
        "unit": "tokens",
    }
    assert payload["unit"] == "tokens"

    items = payload["items"]
    assert len(items) == 2
    token_item = next(item for item in items if item["unit"] == "tokens")
    assert token_item["label"] == "Token 用量"
    assert token_item["used"] == 123_456
    assert token_item["limit"] == 1_000_000
    assert token_item["remaining"] == 876_544
    assert "model" not in token_item, "计量账本没有按模型拆分，不得编造模型名"
    assert token_item["updated_at"]
    edg_item = next(item for item in items if item["unit"] == "edg_cache")
    assert edg_item["label"] == "缓存用量（EDG）"
    assert edg_item["used"] == 100
    assert edg_item["limit"] == 5_000
    assert edg_item["remaining"] == 4_900

    # 周期字段取账面起止：period_end 是周期内最后一天。
    tz = timezone(timedelta(hours=8))
    assert payload["period_start"] == datetime.fromtimestamp(start_ms / 1000, tz).date().isoformat()
    assert payload["period_end"] == datetime.fromtimestamp((end_ms - 1) / 1000, tz).date().isoformat()
    assert payload["resets_at"] == datetime.fromtimestamp(end_ms / 1000, tz).isoformat(timespec="seconds")


def test_usage_without_token_rows_has_no_totals(client):
    account = _register(client, "usage-edg@example.invalid", "Usage Edg Org")
    _expire_trial_balances(client, account["org"]["id"])
    start_ms, end_ms = _current_period()
    _insert_balance(client, account["org"]["id"], "edg_cache", 5_000, 100, start_ms, end_ms, now_ms())

    response = client.get(USAGE_PATH, cookies=_session(account))
    assert response.status_code == 200, response.text
    payload = response.json()
    assert len(payload["items"]) == 1
    assert "totals" not in payload, "没有 token 账面行就不应有汇总"
    assert "credits" not in payload, "没有 token 账面行就不应有积分块"


def test_usage_ignores_expired_period_rows(client):
    account = _register(client, "usage-old@example.invalid", "Usage Old Org")
    _expire_trial_balances(client, account["org"]["id"])
    at = now_ms()
    old_start, old_end = period_bounds("month", at - 40 * 86_400_000)
    _insert_balance(client, account["org"]["id"], "token", 1_000_000, 999_999, old_start, old_end, at)

    response = client.get(USAGE_PATH, cookies=_session(account))
    assert response.status_code == 200, response.text
    assert response.json()["items"] == []


def test_usage_is_read_only(client):
    account = _register(client, "usage-ro@example.invalid", "Usage ReadOnly Org")
    start_ms, end_ms = _current_period()
    _insert_balance(client, account["org"]["id"], "token", 1_000_000, 10, start_ms, end_ms, now_ms())
    balances_before = _count_rows(client, "mt_quota_balances")
    ledger_before = _count_rows(client, "mt_quota_ledger")

    first = client.get(USAGE_PATH, cookies=_session(account))
    second = client.get(USAGE_PATH, cookies=_session(account))
    assert first.status_code == 200 and second.status_code == 200
    assert first.json() == second.json()
    # GET 绝不以读操作触发额度授予或写账。
    assert _count_rows(client, "mt_quota_balances") == balances_before
    assert _count_rows(client, "mt_quota_ledger") == ledger_before


def test_usage_only_exposes_own_orgs(client):
    first = _register(client, "usage-a@example.invalid", "Usage A")
    second = _register(client, "usage-b@example.invalid", "Usage B")
    start_ms, end_ms = _current_period()
    at = now_ms()
    _insert_balance(client, first["org"]["id"], "token", 1_000_000, 111, start_ms, end_ms, at)
    _insert_balance(client, second["org"]["id"], "token", 2_000_000, 222, start_ms, end_ms, at)

    own = client.get(USAGE_PATH, cookies=_session(first)).json()
    other = client.get(USAGE_PATH, cookies=_session(second)).json()
    assert own["totals"]["used"] == 111
    assert own["totals"]["limit"] == 1_000_000
    assert other["totals"]["used"] == 222
    assert other["totals"]["limit"] == 2_000_000
    assert all(item["used"] == 111 for item in own["items"])
    assert all(item["used"] == 222 for item in other["items"])


def test_usage_multi_org_sums_token_totals(client):
    account = _register(client, "usage-multi@example.invalid", "Usage Multi Org")
    user_id = account["user"]["id"]
    start_ms, end_ms = _current_period()
    at = now_ms()
    _insert_balance(client, account["org"]["id"], "token", 1_000_000, 100, start_ms, end_ms, at)
    with _conn(client) as connection:
        connection.execute(
            "INSERT INTO mt_orgs (id,name,status,created_at_ms,updated_at_ms) VALUES(?,?,?,?,?)",
            ("org-second", "Second Org", "active", at, at),
        )
        connection.execute(
            "INSERT INTO mt_memberships (org_id,user_id,role,created_at_ms) VALUES(?,?,?,?)",
            ("org-second", user_id, "member", at),
        )
        connection.commit()
    _insert_balance(client, "org-second", "token", 500_000, 50, start_ms, end_ms, at)

    response = client.get(USAGE_PATH, cookies=_session(account))
    assert response.status_code == 200, response.text
    payload = response.json()
    assert payload["totals"] == {"used": 150, "limit": 1_500_000, "remaining": 1_499_850, "unit": "tokens"}
    assert len(payload["items"]) == 2
    # 多组织时分项 label 带组织 id，避免两行无法区分。
    assert all("·" in item["label"] for item in payload["items"])


def test_usage_remaining_never_negative(client):
    account = _register(client, "usage-neg@example.invalid", "Usage Neg Org")
    start_ms, end_ms = _current_period()
    # granted < consumed 只可能来自历史冲正；剩余按 /me/overview 口径钳在 0。
    _insert_balance(client, account["org"]["id"], "token", 100, 150, start_ms, end_ms, now_ms())

    response = client.get(USAGE_PATH, cookies=_session(account))
    assert response.status_code == 200, response.text
    payload = response.json()
    assert payload["totals"]["remaining"] == 0
    assert payload["items"][0]["remaining"] == 0


def test_usage_returns_credits_block(client):
    """积分口径（P3）：token 汇总之外另给 credits 块，按公布换算表
    输出口径折算（1 积分 = 2000 token）：已用向上取整、额度与剩余
    向下取整；只含积分数字与单位，不含金额、价格、换算率、上游名。"""
    import json

    account = _register(client, "usage-credits@example.invalid", "Usage Credits Org")
    org_id = account["org"]["id"]
    start_ms, end_ms = _current_period()
    at = now_ms()
    _insert_balance(client, org_id, "token", 1_000_000, 123_456, start_ms, end_ms, at)
    _insert_balance(client, org_id, "edg_cache", 5_000, 100, start_ms, end_ms, at)

    response = client.get(USAGE_PATH, cookies=_session(account))
    assert response.status_code == 200, response.text
    payload = response.json()

    # 汇总积分块：123456 token → 已用 ceil = 62；1000000 → 额度 500；
    # 876544 → 剩余 floor = 438。
    assert payload["credits"] == {
        "used": 62,
        "limit": 500,
        "remaining": 438,
        "unit": "credits",
        "basis": "按公布换算表折算，仅供展示",
    }
    # token 分项带 credits 子对象；edg_cache 分项不带。
    token_item = next(item for item in payload["items"] if item["unit"] == "tokens")
    assert token_item["credits"] == {
        "used": 62, "limit": 500, "remaining": 438, "unit": "credits",
    }
    edg_item = next(item for item in payload["items"] if item["unit"] == "edg_cache")
    assert "credits" not in edg_item
    # 用量接口不返回金额 / 价格字段（约定稿 §3.1）。
    dumped = json.dumps(payload)
    assert "price" not in dumped
    assert "amount" not in dumped
    assert "cny" not in dumped.lower()
    assert "usd" not in dumped.lower()
