"""admin_ops 聚合运营台的高危路径补测（任务#13）。

覆盖此前无测试的三类风险：
1. 未授权访问：星辰发放 / 重置卡发放 / 模型接入上架 / 财务用量全部 require_admin，
   匿名必须 401，且不得产生任何账本副作用；
2. 计量与边界：grant/cards 的数值边界、未知组织 404、model-flow 字段校验与重复冲突；
3. 跨组织隔离：给 A 组织发星辰/发卡不得污染 B 组织余额与卡包；finance/usage 的
   org_id 过滤必须真的只统计该组织。

只读生产代码，断言一律「状态码 + 响应体 code + 数据库副作用」三件套。
"""
from __future__ import annotations

from contextlib import closing

import pytest

from app.db import connect
from app.multitenant.util import new_id, now_ms
from app import rewards

PASSWORD = "correct horse battery"


def _register(client, email: str, org_name: str = "Ops Org"):
    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    response = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": org_name, "device_name": "pytest",
        "agreements": agreements,
    })
    assert response.status_code == 201, response.text
    data = response.json()
    return data["user"]["id"], data["memberships"][0]["org_id"], {"X-CSRF-Token": data["csrf_token"]}


def _star_balance(client, org_id: str) -> int:
    db = client.app.state.gateway_db
    with db.connection() as connection:
        return rewards.balance_of(connection, org_id)


def _ledger_count(client, org_id: str) -> int:
    db = client.app.state.gateway_db
    with db.connection() as connection:
        return int(connection.execute(
            "SELECT COUNT(*) AS n FROM mt_star_ledger WHERE org_id=?", (org_id,),
        ).fetchone()["n"])


BASE_MODEL_FLOW = {
    "public_id": "marguerite-authz-probe",
    "display_name": "Authz Probe",
    "version": "2026.11",
    "upstream_model": "upstream-probe",
    "provider": "probe-provider",
    "base_url": "https://api.example.invalid",
    "channel_kind": "openai_self_hosted",
    "credential_kind": "env",
    "credential_ref": "PROBE_KEY",
    "context_window": 32768,
    "max_output": 4096,
    "input_micros_per_mtok": 1_000_000,
    "output_micros_per_mtok": 3_000_000,
    "capabilities": ["stream", "tools"],
    "publish": False,
}


# --- 1. 未授权访问：匿名一律 401，且无副作用 ---------------------------------

@pytest.mark.parametrize("method,path", [
    ("GET", "/api/admin/model-flow"),
    ("POST", "/api/admin/model-flow"),
    ("POST", "/api/admin/model-flow/sync"),
    ("POST", "/api/admin/model-flow/marguerite-authz-probe/publish"),
    ("GET", "/api/admin/finance/usage"),
    ("GET", "/api/admin/rewards/overview"),
    ("POST", "/api/admin/rewards/grant"),
    ("POST", "/api/admin/rewards/cards"),
    ("POST", "/api/admin/rewards/cards/no-such-card/revoke"),
])
def test_admin_ops_routes_reject_anonymous(client, method, path):
    response = client.request(method, path, json={})
    assert response.status_code == 401, (method, path, response.text)
    body = response.json()
    assert body["ok"] is False
    assert body["code"] == "UNAUTHORIZED"


def test_anonymous_star_grant_and_card_issue_have_no_side_effect(client):
    _, org_id, _ = _register(client, "anon-ops@example.invalid")
    grant = client.post("/api/admin/rewards/grant", json={
        "org_id": org_id, "amount": 500, "reason": "匿名尝试发放",
    })
    assert grant.status_code == 401
    assert grant.json()["code"] == "UNAUTHORIZED"
    cards = client.post("/api/admin/rewards/cards", json={
        "org_id": org_id, "count": 3, "reason": "匿名尝试发卡",
    })
    assert cards.status_code == 401
    # 余额仍为 0，账本无流水，卡包无卡：匿名写操作不得留下任何痕迹。
    assert _star_balance(client, org_id) == 0
    assert _ledger_count(client, org_id) == 0
    db = client.app.state.gateway_db
    with db.connection() as connection:
        assert int(connection.execute(
            "SELECT COUNT(*) AS n FROM mt_reset_cards WHERE org_id=?", (org_id,),
        ).fetchone()["n"]) == 0


# --- 2. 计量与边界 -----------------------------------------------------------

def test_rewards_grant_unknown_org_is_404_and_ledgers_nothing(client, auth_headers):
    response = client.post("/api/admin/rewards/grant", headers=auth_headers, json={
        "org_id": "org-does-not-exist", "amount": 10, "reason": "未知组织",
    })
    assert response.status_code == 404, response.text
    assert response.json()["code"] == "ORG_NOT_FOUND"
    assert _ledger_count(client, "org-does-not-exist") == 0
    assert _star_balance(client, "org-does-not-exist") == 0


@pytest.mark.parametrize("amount", [0, -5, 100_000_001])
def test_rewards_grant_amount_out_of_range_is_422(client, auth_headers, amount):
    _, org_id, _ = _register(client, f"grant-bound-{amount}@example.invalid")
    response = client.post("/api/admin/rewards/grant", headers=auth_headers, json={
        "org_id": org_id, "amount": amount, "reason": "边界",
    })
    assert response.status_code == 422, response.text
    assert response.json()["code"] == "VALIDATION_ERROR"
    assert _star_balance(client, org_id) == 0
    assert _ledger_count(client, org_id) == 0


def test_rewards_grant_minimum_amount_succeeds(client, auth_headers):
    _, org_id, _ = _register(client, "grant-min@example.invalid")
    response = client.post("/api/admin/rewards/grant", headers=auth_headers, json={
        "org_id": org_id, "amount": 1, "reason": "最小发放",
    })
    assert response.status_code == 200, response.text
    assert response.json()["balance"] == 1
    assert response.json()["duplicate"] is False
    assert _star_balance(client, org_id) == 1


@pytest.mark.parametrize("count", [0, 101])
def test_rewards_cards_count_out_of_range_is_422(client, auth_headers, count):
    _, org_id, _ = _register(client, f"card-bound-{count}@example.invalid")
    response = client.post("/api/admin/rewards/cards", headers=auth_headers, json={
        "org_id": org_id, "count": count, "reason": "边界",
    })
    assert response.status_code == 422, response.text
    assert response.json()["code"] == "VALIDATION_ERROR"
    db = client.app.state.gateway_db
    with db.connection() as connection:
        assert int(connection.execute(
            "SELECT COUNT(*) AS n FROM mt_reset_cards WHERE org_id=?", (org_id,),
        ).fetchone()["n"]) == 0


def test_rewards_cards_unknown_org_is_404(client, auth_headers):
    response = client.post("/api/admin/rewards/cards", headers=auth_headers, json={
        "org_id": "org-nope", "count": 1, "reason": "未知组织",
    })
    assert response.status_code == 404, response.text
    assert response.json()["code"] == "ORG_NOT_FOUND"


def test_issued_card_stores_only_hash_and_hint_not_plaintext(client, auth_headers):
    _, org_id, _ = _register(client, "card-secret@example.invalid")
    issued = client.post("/api/admin/rewards/cards", headers=auth_headers, json={
        "org_id": org_id, "count": 2, "reason": "口令只回显一次",
    })
    assert issued.status_code == 200, issued.text
    cards = issued.json()["cards"]
    assert len(cards) == 2
    codes = {card["code"] for card in cards}
    assert len(codes) == 2  # 两张口令互不相同
    db = client.app.state.gateway_db
    with db.connection() as connection:
        rows = connection.execute(
            "SELECT code_hash,code_hint FROM mt_reset_cards WHERE org_id=?", (org_id,),
        ).fetchall()
    stored = {row["code_hash"] for row in rows}
    for card in cards:
        assert card["code_hint"] == card["code"][-4:]
        # 明文口令绝不落库：库里只有摘要与尾号。
        assert card["code"] not in stored
    assert all(len(row["code_hash"]) == 64 for row in rows)
    assert {row["code_hint"] for row in rows} == {card["code_hint"] for card in cards}


@pytest.mark.parametrize("field,value", [
    ("public_id", "UPPER-case"),
    ("public_id", "-leading-dash"),
    ("base_url", "ftp://api.example.invalid"),
    ("credential_kind", "bogus"),
    ("capabilities", ["stream", "teleport"]),
    ("context_window", 16),
    ("max_output", 1),
])
def test_model_flow_invalid_fields_are_422_and_create_nothing(client, auth_headers, field, value):
    payload = dict(BASE_MODEL_FLOW, **{field: value})
    response = client.post("/api/admin/model-flow", headers=auth_headers, json=payload)
    assert response.status_code == 422, response.text
    assert response.json()["code"] == "VALIDATION_ERROR"
    db = client.app.state.gateway_db
    with db.connection() as connection:
        assert connection.execute(
            "SELECT 1 FROM sf_models WHERE id=?", (BASE_MODEL_FLOW["public_id"],),
        ).fetchone() is None
        assert int(connection.execute(
            "SELECT COUNT(*) AS n FROM gw_channels WHERE name LIKE ?", ("%Authz Probe%",),
        ).fetchone()["n"]) == 0


def test_model_flow_duplicate_public_id_is_409(client, auth_headers):
    first = client.post("/api/admin/model-flow", headers=auth_headers, json=BASE_MODEL_FLOW)
    assert first.status_code == 201, first.text
    again = client.post("/api/admin/model-flow", headers=auth_headers, json=BASE_MODEL_FLOW)
    assert again.status_code == 409, again.text
    assert again.json()["code"] == "MODEL_EXISTS"


# --- 3. 跨组织隔离 -----------------------------------------------------------

def test_star_grant_and_cards_are_org_isolated(client, auth_headers):
    _, org_a, _ = _register(client, "iso-a@example.invalid", "Org A")
    _, org_b, _ = _register(client, "iso-b@example.invalid", "Org B")
    granted = client.post("/api/admin/rewards/grant", headers=auth_headers, json={
        "org_id": org_a, "amount": 70, "reason": "只给 A",
    })
    assert granted.status_code == 200, granted.text
    issued = client.post("/api/admin/rewards/cards", headers=auth_headers, json={
        "org_id": org_a, "count": 2, "reason": "只给 A",
    })
    assert issued.status_code == 200, issued.text

    assert _star_balance(client, org_a) == 70
    assert _star_balance(client, org_b) == 0
    assert _ledger_count(client, org_b) == 0

    overview_b = client.get(f"/api/admin/rewards/overview?org_id={org_b}", headers=auth_headers)
    assert overview_b.status_code == 200, overview_b.text
    body_b = overview_b.json()
    assert body_b["totals"]["stars"] == 0
    assert body_b["cards"] == []
    assert body_b["ledger"] == []

    overview_a = client.get(f"/api/admin/rewards/overview?org_id={org_a}", headers=auth_headers)
    assert overview_a.json()["totals"]["stars"] == 70
    assert len(overview_a.json()["cards"]) == 2


def _insert_usage(client, org_id: str, amount_micros: int, total_tokens: int):
    at = now_ms()
    with closing(connect(client.app.state.settings.database_url)) as connection:
        connection.execute(
            """INSERT INTO gw_usage
            (id,request_id,org_id,key_id,channel_id,public_model,upstream_provider,upstream_model,
             upstream_version,source_type,prompt_tokens,cached_tokens,completion_tokens,reasoning_tokens,
             total_tokens,usage_source,input_micros_per_mtok,output_micros_per_mtok,amount_micros,
             currency,created_at_ms)
            VALUES(?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?,?)""",
            (new_id(), new_id(), org_id, "key_x", "gwch_x", "marguerite-chat-pro",
             "probe", "upstream-probe", "2026.11", "self_hosted",
             total_tokens, 0, 0, 0, total_tokens, "upstream",
             1_000_000, 3_000_000, amount_micros, "CNY", at),
        )
        connection.commit()


def test_finance_usage_org_filter_only_counts_that_org(client, auth_headers):
    _insert_usage(client, "org-finance-a", 3_500, 1500)
    _insert_usage(client, "org-finance-b", 9_000, 4000)
    response = client.get("/api/admin/finance/usage?days=7&org_id=org-finance-a", headers=auth_headers)
    assert response.status_code == 200, response.text
    data = response.json()
    assert data["available"] is True
    assert {row["key"] for row in data["by_org"]} == {"org-finance-a"}
    assert data["totals"]["amount_micros"] == 3_500
    assert data["totals"]["total_tokens"] == 1500
    # 不带过滤时两个组织都在（管理员全局视角），证明过滤确实生效而非数据缺失。
    everything = client.get("/api/admin/finance/usage?days=7", headers=auth_headers)
    assert {row["key"] for row in everything.json()["by_org"]} == {"org-finance-a", "org-finance-b"}
    assert everything.json()["totals"]["amount_micros"] == 12_500