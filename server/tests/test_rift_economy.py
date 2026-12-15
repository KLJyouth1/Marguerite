"""裂隙行动箱体/开箱经济 API 契约测试。

全部用例走真实 FastAPI 应用与 TestClient，复用 conftest 的临时 SQLite 库与官网既有
device-code 账号流程，不触碰 server/data/site.db。测试只在临时库里为账号注入初始积分
作为前置余额，其余扣费、发放、幂等与审计全部经真实接口与数据库回读验证。
"""
from __future__ import annotations

import json
import sqlite3

from app import rift_economy

PASSWORD = "correct horse battery"


def _db_path(client) -> str:
    return client.app.state.settings.database_url.removeprefix("sqlite:///")


def _register_and_device_token(client, email: str = "rift-economy@example.com") -> dict:
    """注册官方账号并通过 device code 流程换取 Bearer access token。"""
    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    registered = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": "Rift Economy Org",
        "device_name": "pytest", "agreements": agreements,
    })
    assert registered.status_code == 201, registered.text
    identity = registered.json()
    csrf = identity["csrf_token"]
    org_id = identity["memberships"][0]["org_id"]

    challenge = client.post("/api/v1/auth/device/code", json={}).json()
    approved = client.post("/api/v1/auth/device/verify", json={
        "user_code": challenge["user_code"], "org_id": org_id, "action": "approve",
    }, headers={"X-CSRF-Token": csrf})
    assert approved.status_code == 200, approved.text
    token_response = client.post("/api/v1/auth/device/token", json={
        "device_code": challenge["device_code"],
    })
    assert token_response.status_code == 200, token_response.text
    tokens = token_response.json()
    assert tokens["access_token"]
    return {
        "token": tokens["access_token"],
        "headers": {"Authorization": f"Bearer {tokens['access_token']}"},
        "user_id": identity["user"]["id"],
        "org_id": org_id,
        "identity": identity,
    }


def _seed_points(client, user_id: str, points: int) -> None:
    """测试前置：在临时库里给账号钱包设置初始积分（真实扣费仍由接口完成）。"""
    with sqlite3.connect(_db_path(client)) as connection:
        row = connection.execute(
            "SELECT user_id FROM eco_wallets WHERE user_id=?", (user_id,)
        ).fetchone()
        if row is None:
            connection.execute(
                """INSERT INTO eco_wallets
                (user_id, email, points, credits_cents, lifetime_points, lifetime_credits_cents, updated_at)
                VALUES (?, '', ?, 0, 0, 0, '2026-12-01T00:00:00+08:00')""",
                (user_id, points),
            )
        else:
            connection.execute(
                "UPDATE eco_wallets SET points=? WHERE user_id=?", (points, user_id)
            )
        connection.commit()


def _count(client, sql: str, params: tuple = ()) -> int:
    with sqlite3.connect(_db_path(client)) as connection:
        table = sql.split("FROM", 1)[1].split()[0]
        exists = connection.execute(
            "SELECT 1 FROM sqlite_master WHERE type='table' AND name=?", (table,)
        ).fetchone()
        if exists is None:
            return 0
        return int(connection.execute(sql, params).fetchone()[0])


# ---------------------------------------------------------------------------
# a. 目录与权重抽取
# ---------------------------------------------------------------------------

def test_crate_catalog_contract(client):
    response = client.get("/api/v1/rift/economy/crates")
    assert response.status_code == 200, response.text
    assert response.headers.get("cache-control") == "no-store"
    payload = response.json()
    assert payload["count"] == 3
    assert payload["currency"] == "AP"
    assert payload["source"] == "rift_economy.catalog"
    crates = payload["crates"]
    assert [crate["id"] for crate in crates] == ["supply", "armory", "prototype"]
    assert [crate["name"] for crate in crates] == ["补给箱", "军械箱", "原型箱"]
    for crate in crates:
        assert crate["price_points"] > 0
        assert crate["currency"] == "AP"
        assert crate["description"]
        items = crate["items"]
        assert items
        assert sum(item["weight"] for item in items) > 0
        item_ids = [item["id"] for item in items]
        assert len(item_ids) == len(set(item_ids))
        for item in items:
            assert item["name"]
            assert item["weight"] > 0
            assert item["rarity"] in rift_economy.RARITY_LABELS
            assert item["rarity_label"] == rift_economy.RARITY_LABELS[item["rarity"]]


def test_roll_item_uses_weighted_ranges():
    crate = rift_economy.find_crate("supply")
    assert crate is not None
    total = sum(item["weight"] for item in crate["items"])
    assert total == 100
    seen_totals: list[int] = []

    def fake_randbelow(bound: int) -> int:
        seen_totals.append(bound)
        return 0

    assert rift_economy.roll_item(crate, randbelow=fake_randbelow)["id"] == "medkit"
    assert seen_totals == [100]

    # 按累计区间逐项验证边界：medkit 0-44、ammo_box 45-74、tactical_light 75-92、plate_carrier 93-99
    expectations = [
        (0, "medkit"), (44, "medkit"),
        (45, "ammo_box"), (74, "ammo_box"),
        (75, "tactical_light"), (92, "tactical_light"),
        (93, "plate_carrier"), (99, "plate_carrier"),
    ]
    def fixed(value: int):
        return lambda _bound: value

    for ticket, expected in expectations:
        rolled = rift_economy.roll_item(crate, randbelow=fixed(ticket))
        assert rolled["id"] == expected, (ticket, rolled)
    reached = {
        rift_economy.roll_item(crate, randbelow=fixed(ticket))["id"]
        for ticket in range(total)
    }
    assert reached == {item["id"] for item in crate["items"]}


# ---------------------------------------------------------------------------
# b. 鉴权 / 参数校验 / 积分不足
# ---------------------------------------------------------------------------

def test_economy_endpoints_require_auth(client):
    for method, path, body, extra in (
        ("GET", "/api/v1/rift/economy/crates", None, {}),
    ):
        # 目录是公开读取，不应被误加上鉴权
        response = client.request(method, path, json=body, headers=extra)
        assert response.status_code == 200, (path, response.text)

    for method, path, body, extra in (
        ("GET", "/api/v1/rift/economy/inventory", None, {}),
        ("POST", "/api/v1/rift/economy/crates/open", {"crate_id": "supply"}, {"Idempotency-Key": "anon-1"}),
    ):
        response = client.request(method, path, json=body, headers=extra)
        assert response.status_code == 401, (path, response.text)
        assert response.json()["code"] == "RIFT_AUTH_REQUIRED"


def test_open_rejects_bad_key_unknown_crate_and_insufficient_points(client):
    player = _register_and_device_token(client, "rift-poor@example.com")
    headers = player["headers"]

    missing = client.post(
        "/api/v1/rift/economy/crates/open", headers=headers, json={"crate_id": "supply"},
    )
    assert missing.status_code == 400, missing.text
    assert missing.json()["code"] == "RIFT_IDEMPOTENCY_REQUIRED"
    too_long = client.post(
        "/api/v1/rift/economy/crates/open",
        headers={**headers, "Idempotency-Key": "k" * 121},
        json={"crate_id": "supply"},
    )
    assert too_long.status_code == 400, too_long.text
    assert too_long.json()["code"] == "RIFT_IDEMPOTENCY_REQUIRED"

    unknown = client.post(
        "/api/v1/rift/economy/crates/open",
        headers={**headers, "Idempotency-Key": "unknown-crate-1"},
        json={"crate_id": "does-not-exist"},
    )
    assert unknown.status_code == 404, unknown.text
    assert unknown.json()["code"] == "RIFT_CRATE_NOT_FOUND"

    # 初始钱包 0 积分：开箱必须 402 且不产生任何发放/账本/开箱记录
    wallet = client.get("/api/eco/wallet", headers=headers)
    assert wallet.status_code == 200, wallet.text
    assert wallet.json()["points"] == 0
    denied = client.post(
        "/api/v1/rift/economy/crates/open",
        headers={**headers, "Idempotency-Key": "poor-open-1"},
        json={"crate_id": "supply"},
    )
    assert denied.status_code == 402, denied.text
    assert denied.json()["code"] == "ECO_POINTS_INSUFFICIENT"
    assert client.get("/api/eco/wallet", headers=headers).json()["points"] == 0
    assert _count(client, "SELECT COUNT(*) FROM eco_wallet_ledger WHERE user_id=?", (player["user_id"],)) == 0
    assert _count(client, "SELECT COUNT(*) FROM rift_inventory WHERE user_id=?", (player["user_id"],)) == 0
    assert _count(client, "SELECT COUNT(*) FROM rift_crate_opens WHERE user_id=?", (player["user_id"],)) == 0
    assert _count(client, "SELECT COUNT(*) FROM rift_audit WHERE user_id=?", (player["user_id"],)) == 0


def test_second_open_rejected_when_remaining_points_insufficient(client):
    player = _register_and_device_token(client, "rift-leftover@example.com")
    headers = player["headers"]
    _seed_points(client, player["user_id"], 150)

    first = client.post(
        "/api/v1/rift/economy/crates/open",
        headers={**headers, "Idempotency-Key": "leftover-open-1"},
        json={"crate_id": "supply"},
    )
    assert first.status_code == 200, first.text
    assert first.json()["wallet"]["points"] == 50

    second = client.post(
        "/api/v1/rift/economy/crates/open",
        headers={**headers, "Idempotency-Key": "leftover-open-2"},
        json={"crate_id": "armory"},
    )
    assert second.status_code == 402, second.text
    assert second.json()["code"] == "ECO_POINTS_INSUFFICIENT"
    assert client.get("/api/eco/wallet", headers=headers).json()["points"] == 50
    assert client.get("/api/v1/rift/economy/inventory", headers=headers).json()["count"] == 1
    assert _count(
        client, "SELECT COUNT(*) FROM eco_wallet_ledger WHERE user_id=? AND kind='crate_open'",
        (player["user_id"],),
    ) == 1


# ---------------------------------------------------------------------------
# c. 成功开箱 + 钱包扣减 + 幂等重放 + 冲突
# ---------------------------------------------------------------------------

def test_open_deducts_wallet_grants_item_and_is_idempotent(client):
    player = _register_and_device_token(client, "rift-open@example.com")
    headers = player["headers"]
    catalog = client.get("/api/v1/rift/economy/crates").json()
    supply = next(crate for crate in catalog["crates"] if crate["id"] == "supply")
    price = supply["price_points"]
    valid_items = {item["id"]: item for item in supply["items"]}

    _seed_points(client, player["user_id"], 1000)
    wallet_before = client.get("/api/eco/wallet", headers=headers)
    assert wallet_before.status_code == 200, wallet_before.text
    assert wallet_before.json()["points"] == 1000

    opened = client.post(
        "/api/v1/rift/economy/crates/open",
        headers={**headers, "Idempotency-Key": "open-supply-1"},
        json={"crate_id": "supply"},
    )
    assert opened.status_code == 200, opened.text
    assert opened.headers.get("cache-control") == "no-store"
    data = opened.json()
    assert data["duplicate"] is False
    assert data["crate_id"] == "supply"
    assert data["crate_name"] == "补给箱"
    assert data["price_points"] == price
    assert data["currency"] == "AP"
    assert data["item"]["id"] in valid_items
    expected_item = valid_items[data["item"]["id"]]
    assert data["item"]["name"] == expected_item["name"]
    assert data["item"]["rarity"] == expected_item["rarity"]
    assert data["wallet"] == {"points": 1000 - price, "points_spent": price, "currency": "AP"}
    assert data["open_id"].startswith("ropen_")
    assert data["grant"]["id"].startswith("rgrant_")
    assert data["ledger_id"].startswith("eled_")
    assert data["created_at"]
    open_id = data["open_id"]
    grant_id = data["grant"]["id"]

    wallet_after = client.get("/api/eco/wallet", headers=headers)
    assert wallet_after.status_code == 200, wallet_after.text
    wallet_payload = wallet_after.json()
    assert wallet_payload["points"] == 1000 - price
    assert any(
        entry["id"] == data["ledger_id"]
        and entry["kind"] == "crate_open"
        and entry["points_delta"] == -price
        for entry in wallet_payload["ledger"]
    )

    inventory = client.get("/api/v1/rift/economy/inventory", headers=headers)
    assert inventory.status_code == 200, inventory.text
    assert inventory.headers.get("cache-control") == "no-store"
    inventory_payload = inventory.json()
    assert inventory_payload["count"] == 1
    grant = inventory_payload["items"][0]
    assert grant["id"] == grant_id
    assert grant["crate_id"] == "supply"
    assert grant["item_id"] == data["item"]["id"]
    assert grant["item_name"] == data["item"]["name"]
    assert grant["rarity"] == data["item"]["rarity"]
    assert grant["open_id"] == open_id
    assert grant["acquired_at"] == data["created_at"]

    # DB 回读：钱包、账本、物品、开箱快照、审计行全部落库且一致
    with sqlite3.connect(_db_path(client)) as connection:
        assert connection.execute(
            "SELECT points FROM eco_wallets WHERE user_id=?", (player["user_id"],)
        ).fetchone()[0] == 1000 - price
        ledger_rows = connection.execute(
            "SELECT id, kind, points_delta, credits_delta_cents, ref FROM eco_wallet_ledger WHERE user_id=?",
            (player["user_id"],),
        ).fetchall()
        assert ledger_rows == [
            (data["ledger_id"], "crate_open", -price, 0, "crate:supply:open-supply-1")
        ]
        inventory_row = connection.execute(
            "SELECT user_id, crate_id, item_id, item_name, rarity, open_id, idem_key FROM rift_inventory WHERE id=?",
            (grant_id,),
        ).fetchone()
        assert inventory_row == (
            player["user_id"], "supply", data["item"]["id"], data["item"]["name"],
            data["item"]["rarity"], open_id, "open-supply-1",
        )
        open_row = connection.execute(
            "SELECT user_id, idem_key, crate_id, price_points, item_id, grant_id, ledger_id, points_after "
            "FROM rift_crate_opens WHERE id=?",
            (open_id,),
        ).fetchone()
        assert open_row == (
            player["user_id"], "open-supply-1", "supply", price,
            data["item"]["id"], grant_id, data["ledger_id"], 1000 - price,
        )
        audit_rows = connection.execute(
            "SELECT user_id, org_id, action, run_id, detail_json FROM rift_audit WHERE user_id=? AND action='crate_opened'",
            (player["user_id"],),
        ).fetchall()
        assert len(audit_rows) == 1
        assert audit_rows[0][0] == player["user_id"]
        assert audit_rows[0][1] == player["org_id"]
        assert audit_rows[0][2] == "crate_opened"
        assert audit_rows[0][3] == ""
        detail = json.loads(audit_rows[0][4])
        assert detail["open_id"] == open_id
        assert detail["crate_id"] == "supply"
        assert detail["item_id"] == data["item"]["id"]
        assert detail["price_points"] == price
        assert detail["grant_id"] == grant_id
        assert detail["ledger_id"] == data["ledger_id"]
        assert detail["points_after"] == 1000 - price

    # 幂等重放：同键同箱体返回同一结果，且不重复扣费/发放/审计
    replay = client.post(
        "/api/v1/rift/economy/crates/open",
        headers={**headers, "Idempotency-Key": "open-supply-1"},
        json={"crate_id": "supply"},
    )
    assert replay.status_code == 200, replay.text
    replayed = replay.json()
    assert replayed["duplicate"] is True
    for field in (
        "open_id", "crate_id", "crate_name", "price_points", "currency",
        "item", "grant", "wallet", "ledger_id", "created_at",
    ):
        assert replayed[field] == data[field], field
    assert client.get("/api/eco/wallet", headers=headers).json()["points"] == 1000 - price
    assert client.get("/api/v1/rift/economy/inventory", headers=headers).json()["count"] == 1
    assert _count(client, "SELECT COUNT(*) FROM eco_wallet_ledger WHERE user_id=?", (player["user_id"],)) == 1
    assert _count(client, "SELECT COUNT(*) FROM rift_inventory WHERE user_id=?", (player["user_id"],)) == 1
    assert _count(client, "SELECT COUNT(*) FROM rift_crate_opens WHERE user_id=?", (player["user_id"],)) == 1
    assert _count(client, "SELECT COUNT(*) FROM rift_audit WHERE user_id=?", (player["user_id"],)) == 1

    # 同键不同箱体：409 冲突，不扣费不发放
    conflict = client.post(
        "/api/v1/rift/economy/crates/open",
        headers={**headers, "Idempotency-Key": "open-supply-1"},
        json={"crate_id": "armory"},
    )
    assert conflict.status_code == 409, conflict.text
    assert conflict.json()["code"] == "RIFT_CRATE_IDEMPOTENCY_CONFLICT"
    assert client.get("/api/eco/wallet", headers=headers).json()["points"] == 1000 - price
    assert client.get("/api/v1/rift/economy/inventory", headers=headers).json()["count"] == 1
    assert _count(client, "SELECT COUNT(*) FROM rift_audit WHERE user_id=?", (player["user_id"],)) == 1


# ---------------------------------------------------------------------------
# d. 用户隔离：同幂等键跨用户独立、库存互不可见
# ---------------------------------------------------------------------------

def test_idempotency_key_scoped_per_user_and_inventory_isolated(client):
    player1 = _register_and_device_token(client, "rift-iso1@example.com")
    player2 = _register_and_device_token(client, "rift-iso2@example.com")
    _seed_points(client, player1["user_id"], 1000)
    _seed_points(client, player2["user_id"], 1000)

    first = client.post(
        "/api/v1/rift/economy/crates/open",
        headers={**player1["headers"], "Idempotency-Key": "shared-key"},
        json={"crate_id": "supply"},
    )
    assert first.status_code == 200, first.text
    assert first.json()["duplicate"] is False

    second = client.post(
        "/api/v1/rift/economy/crates/open",
        headers={**player2["headers"], "Idempotency-Key": "shared-key"},
        json={"crate_id": "supply"},
    )
    assert second.status_code == 200, second.text
    assert second.json()["duplicate"] is False
    assert second.json()["open_id"] != first.json()["open_id"]
    assert second.json()["grant"]["id"] != first.json()["grant"]["id"]

    inv1 = client.get("/api/v1/rift/economy/inventory", headers=player1["headers"]).json()
    inv2 = client.get("/api/v1/rift/economy/inventory", headers=player2["headers"]).json()
    assert inv1["count"] == 1
    assert inv2["count"] == 1
    assert inv1["items"][0]["id"] == first.json()["grant"]["id"]
    assert inv2["items"][0]["id"] == second.json()["grant"]["id"]
    assert client.get("/api/eco/wallet", headers=player1["headers"]).json()["points"] == 1000 - first.json()["price_points"]
    assert client.get("/api/eco/wallet", headers=player2["headers"]).json()["points"] == 1000 - second.json()["price_points"]
    assert _count(client, "SELECT COUNT(*) FROM rift_audit WHERE action='crate_opened'") == 2


# ---------------------------------------------------------------------------
# e. 玩家间市场：挂单 / 浏览 / 购买 / 取消 / 幂等 / 数据库回读
# ---------------------------------------------------------------------------

def _market_post(client, path: str, player: dict, key: str | None, payload: dict):
    headers = dict(player["headers"])
    if key is not None:
        headers["Idempotency-Key"] = key
    return client.post(f"/api/v1/rift/economy{path}", headers=headers, json=payload)


def _open_item(client, player: dict, key: str, crate_id: str = "supply") -> dict:
    response = _market_post(client, "/crates/open", player, key, {"crate_id": crate_id})
    assert response.status_code == 200, response.text
    return response.json()


def test_market_list_browse_buy_flow_and_db_readback(client):
    seller = _register_and_device_token(client, "rift-market-seller@example.com")
    buyer = _register_and_device_token(client, "rift-market-buyer@example.com")
    _seed_points(client, seller["user_id"], 1000)
    _seed_points(client, buyer["user_id"], 1000)

    opened = _open_item(client, seller, "seller-open-1")
    inventory_id = opened["grant"]["id"]
    item_id = opened["item"]["id"]
    item_name = opened["item"]["name"]
    rarity = opened["item"]["rarity"]
    seller_points_after_open = 1000 - opened["price_points"]

    # 初始库存：新字段 listed=False 且基础字段齐全
    inventory_before = client.get("/api/v1/rift/economy/inventory", headers=seller["headers"])
    assert inventory_before.status_code == 200, inventory_before.text
    item = inventory_before.json()["items"][0]
    assert item["id"] == inventory_id
    assert item["item_id"] == item_id
    assert item["item_name"] == item_name
    assert item["rarity"] == rarity
    assert item["acquired_at"] == opened["created_at"]
    assert item["listed"] is False

    # 公开市场初始为空
    market_before = client.get("/api/v1/rift/economy/market")
    assert market_before.status_code == 200, market_before.text
    assert market_before.headers.get("cache-control") == "no-store"
    assert market_before.json() == {"listings": []}

    # 挂单
    price = 250
    listed = _market_post(
        client, "/market/list", seller, "list-1",
        {"inventory_id": inventory_id, "price_points": price},
    )
    assert listed.status_code == 200, listed.text
    assert listed.headers.get("cache-control") == "no-store"
    listing = listed.json()
    assert set(listing) == {"listing_id", "inventory_id", "price_points", "status"}
    assert listing["inventory_id"] == inventory_id
    assert listing["price_points"] == price
    assert listing["status"] == "active"
    listing_id = listing["listing_id"]
    assert listing_id.startswith("rlist_")

    # 挂单后库存 listed=True
    inventory_listed = client.get("/api/v1/rift/economy/inventory", headers=seller["headers"]).json()
    assert inventory_listed["items"][0]["listed"] is True

    # 公开浏览：字段严格符合契约
    market = client.get("/api/v1/rift/economy/market")
    assert market.status_code == 200, market.text
    assert market.headers.get("cache-control") == "no-store"
    market_payload = market.json()
    assert set(market_payload) == {"listings"}
    assert len(market_payload["listings"]) == 1
    entry = market_payload["listings"][0]
    assert set(entry) == {
        "id", "seller_name", "item_id", "item_name", "rarity", "price_points", "created_at",
    }
    assert entry["id"] == listing_id
    assert entry["seller_name"] == "rift-market-seller"
    assert entry["item_id"] == item_id
    assert entry["item_name"] == item_name
    assert entry["rarity"] == rarity
    assert entry["price_points"] == price
    assert entry["created_at"]

    # 挂单幂等重放返回同一结果；同键不同请求 409
    replay_list = _market_post(
        client, "/market/list", seller, "list-1",
        {"inventory_id": inventory_id, "price_points": price},
    )
    assert replay_list.status_code == 200, replay_list.text
    assert replay_list.json() == listing
    list_conflict = _market_post(
        client, "/market/list", seller, "list-1",
        {"inventory_id": inventory_id, "price_points": price + 1},
    )
    assert list_conflict.status_code == 409, list_conflict.text
    assert list_conflict.json()["code"] == "RIFT_MARKET_IDEMPOTENCY_CONFLICT"

    # 卖家不能购买自己的挂单
    self_buy = _market_post(
        client, "/market/buy", seller, "self-buy-1", {"listing_id": listing_id},
    )
    assert self_buy.status_code == 409, self_buy.text
    assert self_buy.json()["code"] == "RIFT_MARKET_SELF_BUY"
    assert client.get("/api/eco/wallet", headers=seller["headers"]).json()["points"] == seller_points_after_open
    assert len(client.get("/api/v1/rift/economy/market").json()["listings"]) == 1

    # 买家购买
    buyer_points_before = client.get("/api/eco/wallet", headers=buyer["headers"]).json()["points"]
    assert buyer_points_before == 1000
    bought = _market_post(
        client, "/market/buy", buyer, "buy-1", {"listing_id": listing_id},
    )
    assert bought.status_code == 200, bought.text
    assert bought.headers.get("cache-control") == "no-store"
    result = bought.json()
    assert set(result) == {"listing_id", "item_id", "item_name", "price_points", "wallet_points"}
    assert result == {
        "listing_id": listing_id,
        "item_id": item_id,
        "item_name": item_name,
        "price_points": price,
        "wallet_points": buyer_points_before - price,
    }

    # 双方钱包与账本
    buyer_wallet = client.get("/api/eco/wallet", headers=buyer["headers"]).json()
    assert buyer_wallet["points"] == buyer_points_before - price
    assert any(
        entry["kind"] == "market_buy" and entry["points_delta"] == -price
        for entry in buyer_wallet["ledger"]
    )
    seller_wallet = client.get("/api/eco/wallet", headers=seller["headers"]).json()
    assert seller_wallet["points"] == seller_points_after_open + price
    assert any(
        entry["kind"] == "market_sell" and entry["points_delta"] == price
        for entry in seller_wallet["ledger"]
    )

    # 库存所有权转移：卖家不再持有，买家持有且 listed=False
    seller_inventory = client.get("/api/v1/rift/economy/inventory", headers=seller["headers"]).json()
    assert seller_inventory["count"] == 0
    buyer_inventory = client.get("/api/v1/rift/economy/inventory", headers=buyer["headers"]).json()
    assert buyer_inventory["count"] == 1
    buyer_item = buyer_inventory["items"][0]
    assert buyer_item["id"] == inventory_id
    assert buyer_item["item_id"] == item_id
    assert buyer_item["item_name"] == item_name
    assert buyer_item["rarity"] == rarity
    assert buyer_item["listed"] is False
    assert buyer_item["acquired_at"]

    # 售出后市场不再展示
    assert client.get("/api/v1/rift/economy/market").json() == {"listings": []}

    # 已售出挂单：新幂等键拒绝；同键重放返回原结果且不再发生任何资金/物品变动
    late = _market_post(
        client, "/market/buy", buyer, "buy-late-1", {"listing_id": listing_id},
    )
    assert late.status_code == 409, late.text
    assert late.json()["code"] == "RIFT_MARKET_LISTING_INACTIVE"
    unknown = _market_post(
        client, "/market/buy", buyer, "buy-unknown-1", {"listing_id": "rlist_missing"},
    )
    assert unknown.status_code == 404, unknown.text
    assert unknown.json()["code"] == "RIFT_MARKET_LISTING_NOT_FOUND"

    ledger_before_replay = _count(client, "SELECT COUNT(*) FROM eco_wallet_ledger WHERE user_id IN (?, ?)", (seller["user_id"], buyer["user_id"]))
    audit_before_replay = _count(client, "SELECT COUNT(*) FROM rift_audit WHERE action IN ('market_bought','market_sold')")
    replay_buy = _market_post(
        client, "/market/buy", buyer, "buy-1", {"listing_id": listing_id},
    )
    assert replay_buy.status_code == 200, replay_buy.text
    assert replay_buy.json() == result
    assert client.get("/api/eco/wallet", headers=buyer["headers"]).json()["points"] == buyer_points_before - price
    assert client.get("/api/eco/wallet", headers=seller["headers"]).json()["points"] == seller_points_after_open + price
    assert _count(client, "SELECT COUNT(*) FROM eco_wallet_ledger WHERE user_id IN (?, ?)", (seller["user_id"], buyer["user_id"])) == ledger_before_replay
    assert _count(client, "SELECT COUNT(*) FROM rift_audit WHERE action IN ('market_bought','market_sold')") == audit_before_replay
    assert _count(client, "SELECT COUNT(*) FROM rift_inventory WHERE user_id=?", (buyer["user_id"],)) == 1
    assert _count(client, "SELECT COUNT(*) FROM rift_inventory WHERE user_id=?", (seller["user_id"],)) == 0
    buy_conflict = _market_post(
        client, "/market/buy", buyer, "buy-1", {"listing_id": "rlist_other"},
    )
    assert buy_conflict.status_code == 409, buy_conflict.text
    assert buy_conflict.json()["code"] == "RIFT_MARKET_IDEMPOTENCY_CONFLICT"

    # 已售出挂单不可取消
    cancel_sold = _market_post(
        client, "/market/cancel", seller, "cancel-sold-1", {"listing_id": listing_id},
    )
    assert cancel_sold.status_code == 409, cancel_sold.text
    assert cancel_sold.json()["code"] == "RIFT_MARKET_LISTING_INACTIVE"

    # DB 回读：挂单、行动幂等记录、库存归属、双方账本、双方审计
    with sqlite3.connect(_db_path(client)) as connection:
        listing_row = connection.execute(
            """SELECT inventory_id, seller_user_id, seller_name, item_id, item_name, rarity,
            price_points, status, buyer_user_id, active_inventory_id, sold_at, cancelled_at
            FROM rift_market_listings WHERE id=?""",
            (listing_id,),
        ).fetchone()
        assert listing_row is not None
        assert listing_row[0] == inventory_id
        assert listing_row[1] == seller["user_id"]
        assert listing_row[2] == "rift-market-seller"
        assert listing_row[3:6] == (item_id, item_name, rarity)
        assert listing_row[6] == price
        assert listing_row[7] == "sold"
        assert listing_row[8] == buyer["user_id"]
        assert listing_row[9] is None
        assert listing_row[10]
        assert listing_row[11] == ""

        inventory_row = connection.execute(
            "SELECT user_id, item_id, item_name, rarity, idem_key, created_at FROM rift_inventory WHERE id=?",
            (inventory_id,),
        ).fetchone()
        assert inventory_row == (
            buyer["user_id"], item_id, item_name, rarity,
            f"market:{listing_id}", listing_row[10],
        )

        buyer_ledger = connection.execute(
            "SELECT kind, points_delta, ref FROM eco_wallet_ledger WHERE user_id=? AND kind='market_buy'",
            (buyer["user_id"],),
        ).fetchall()
        assert buyer_ledger == [("market_buy", -price, f"market:{listing_id}:buyer")]
        seller_ledger = connection.execute(
            "SELECT kind, points_delta, ref FROM eco_wallet_ledger WHERE user_id=? AND kind='market_sell'",
            (seller["user_id"],),
        ).fetchall()
        assert seller_ledger == [("market_sell", price, f"market:{listing_id}:seller")]

        buyer_audit = connection.execute(
            "SELECT org_id, detail_json FROM rift_audit WHERE user_id=? AND action='market_bought'",
            (buyer["user_id"],),
        ).fetchall()
        assert len(buyer_audit) == 1
        assert buyer_audit[0][0] == buyer["org_id"]
        buyer_detail = json.loads(buyer_audit[0][1])
        assert buyer_detail["listing_id"] == listing_id
        assert buyer_detail["item_id"] == item_id
        assert buyer_detail["price_points"] == price
        assert buyer_detail["wallet_points"] == buyer_points_before - price

        seller_audit = connection.execute(
            "SELECT org_id, detail_json FROM rift_audit WHERE user_id=? AND action='market_sold'",
            (seller["user_id"],),
        ).fetchall()
        assert len(seller_audit) == 1
        assert seller_audit[0][0] == seller["org_id"]
        seller_detail = json.loads(seller_audit[0][1])
        assert seller_detail["listing_id"] == listing_id
        assert seller_detail["buyer_user_id"] == buyer["user_id"]
        assert seller_detail["price_points"] == price
        assert seller_detail["wallet_points"] == seller_points_after_open + price

        actions = connection.execute(
            "SELECT action, idem_key FROM rift_market_actions WHERE user_id=? ORDER BY action",
            (buyer["user_id"],),
        ).fetchall()
        assert actions == [("buy", "buy-1")]
        seller_actions = connection.execute(
            "SELECT action, idem_key FROM rift_market_actions WHERE user_id=? ORDER BY action",
            (seller["user_id"],),
        ).fetchall()
        assert seller_actions == [("list", "list-1")]


def test_market_cancel_permissions_relisting_and_auth(client):
    # 公开市场无需登录
    public = client.get("/api/v1/rift/economy/market")
    assert public.status_code == 200, public.text
    assert public.json() == {"listings": []}

    # 写接口匿名 401
    for path, payload in (
        ("/market/list", {"inventory_id": "rgrant_x", "price_points": 10}),
        ("/market/buy", {"listing_id": "rlist_x"}),
        ("/market/cancel", {"listing_id": "rlist_x"}),
    ):
        anonymous = client.post(
            f"/api/v1/rift/economy{path}",
            headers={"Idempotency-Key": "anon-1"}, json=payload,
        )
        assert anonymous.status_code == 401, (path, anonymous.text)
        assert anonymous.json()["code"] == "RIFT_AUTH_REQUIRED"

    seller = _register_and_device_token(client, "rift-cancel-seller@example.com")
    stranger = _register_and_device_token(client, "rift-cancel-stranger@example.com")
    _seed_points(client, seller["user_id"], 1000)
    opened = _open_item(client, seller, "cancel-seller-open-1")
    inventory_id = opened["grant"]["id"]

    # 已登录但缺 Idempotency-Key → 400
    for path, payload in (
        ("/market/list", {"inventory_id": inventory_id, "price_points": 100}),
        ("/market/buy", {"listing_id": "rlist_x"}),
        ("/market/cancel", {"listing_id": "rlist_x"}),
    ):
        missing = _market_post(client, path, seller, None, payload)
        assert missing.status_code == 400, (path, missing.text)
        assert missing.json()["code"] == "RIFT_IDEMPOTENCY_REQUIRED"

    # 价格校验：整数 1-100000
    bad_prices = [0, -1, 100001, "abc", 1.5, True]
    for index, bad_price in enumerate(bad_prices):
        bad = _market_post(
            client, "/market/list", seller, f"bad-price-{index}",
            {"inventory_id": inventory_id, "price_points": bad_price},
        )
        assert bad.status_code == 422, (bad_price, bad.text)

    # 不能挂单别人的库存
    not_mine = _market_post(
        client, "/market/list", stranger, "steal-list-1",
        {"inventory_id": inventory_id, "price_points": 100},
    )
    assert not_mine.status_code == 404, not_mine.text
    assert not_mine.json()["code"] == "RIFT_MARKET_INVENTORY_NOT_FOUND"

    # 正常挂单
    listed = _market_post(
        client, "/market/list", seller, "cancel-list-1",
        {"inventory_id": inventory_id, "price_points": 150},
    )
    assert listed.status_code == 200, listed.text
    listing_id = listed.json()["listing_id"]

    # 同一物品不可重复挂单（不同幂等键）
    duplicate_list = _market_post(
        client, "/market/list", seller, "cancel-list-2",
        {"inventory_id": inventory_id, "price_points": 160},
    )
    assert duplicate_list.status_code == 409, duplicate_list.text
    assert duplicate_list.json()["code"] == "RIFT_MARKET_ALREADY_LISTED"

    # 非卖家不能取消
    not_seller = _market_post(
        client, "/market/cancel", stranger, "stranger-cancel-1",
        {"listing_id": listing_id},
    )
    assert not_seller.status_code == 403, not_seller.text
    assert not_seller.json()["code"] == "RIFT_MARKET_NOT_SELLER"
    assert len(client.get("/api/v1/rift/economy/market").json()["listings"]) == 1

    # 卖家取消
    cancelled = _market_post(
        client, "/market/cancel", seller, "cancel-1", {"listing_id": listing_id},
    )
    assert cancelled.status_code == 200, cancelled.text
    assert cancelled.headers.get("cache-control") == "no-store"
    assert set(cancelled.json()) == {"listing_id", "status"}
    assert cancelled.json() == {"listing_id": listing_id, "status": "cancelled"}
    assert client.get("/api/v1/rift/economy/market").json() == {"listings": []}
    inventory_after_cancel = client.get("/api/v1/rift/economy/inventory", headers=seller["headers"]).json()
    assert inventory_after_cancel["items"][0]["listed"] is False

    # 取消幂等重放；同键不同挂单 409；已取消挂单新键取消 409
    replay_cancel = _market_post(
        client, "/market/cancel", seller, "cancel-1", {"listing_id": listing_id},
    )
    assert replay_cancel.status_code == 200, replay_cancel.text
    assert replay_cancel.json() == cancelled.json()
    cancel_conflict = _market_post(
        client, "/market/cancel", seller, "cancel-1", {"listing_id": "rlist_other"},
    )
    assert cancel_conflict.status_code == 409, cancel_conflict.text
    assert cancel_conflict.json()["code"] == "RIFT_MARKET_IDEMPOTENCY_CONFLICT"
    cancel_again = _market_post(
        client, "/market/cancel", seller, "cancel-2", {"listing_id": listing_id},
    )
    assert cancel_again.status_code == 409, cancel_again.text
    assert cancel_again.json()["code"] == "RIFT_MARKET_LISTING_INACTIVE"

    # 已取消挂单不可购买
    _seed_points(client, stranger["user_id"], 1000)
    buy_cancelled = _market_post(
        client, "/market/buy", stranger, "buy-cancelled-1", {"listing_id": listing_id},
    )
    assert buy_cancelled.status_code == 409, buy_cancelled.text
    assert buy_cancelled.json()["code"] == "RIFT_MARKET_LISTING_INACTIVE"
    assert client.get("/api/eco/wallet", headers=stranger["headers"]).json()["points"] == 1000

    # 取消后可重新挂单，产生新挂单且旧行保持 cancelled
    relisted = _market_post(
        client, "/market/list", seller, "relist-1",
        {"inventory_id": inventory_id, "price_points": 180},
    )
    assert relisted.status_code == 200, relisted.text
    new_listing_id = relisted.json()["listing_id"]
    assert new_listing_id != listing_id
    assert relisted.json()["status"] == "active"
    market_after_relist = client.get("/api/v1/rift/economy/market").json()["listings"]
    assert len(market_after_relist) == 1
    assert market_after_relist[0]["id"] == new_listing_id
    assert client.get("/api/v1/rift/economy/inventory", headers=seller["headers"]).json()["items"][0]["listed"] is True

    with sqlite3.connect(_db_path(client)) as connection:
        rows = connection.execute(
            "SELECT id, status, active_inventory_id, cancelled_at FROM rift_market_listings "
            "WHERE inventory_id=? ORDER BY created_at ASC, id ASC",
            (inventory_id,),
        ).fetchall()
        by_id = {row[0]: row for row in rows}
        assert len(rows) == 2
        assert by_id[listing_id][1] == "cancelled"
        assert by_id[listing_id][2] is None
        assert by_id[listing_id][3]
        assert by_id[new_listing_id][1] == "active"
        assert by_id[new_listing_id][2] == inventory_id
        audit_rows = connection.execute(
            "SELECT action FROM rift_audit WHERE user_id=? AND action LIKE 'market_%' ORDER BY action",
            (seller["user_id"],),
        ).fetchall()
        assert [row[0] for row in audit_rows] == ["market_cancelled", "market_listed", "market_listed"]


def test_market_buy_insufficient_funds_leaves_state_unchanged(client):
    seller = _register_and_device_token(client, "rift-poor-seller@example.com")
    buyer = _register_and_device_token(client, "rift-poor-buyer@example.com")
    _seed_points(client, seller["user_id"], 1000)
    _seed_points(client, buyer["user_id"], 50)
    opened = _open_item(client, seller, "poor-seller-open-1")
    inventory_id = opened["grant"]["id"]
    seller_points = 1000 - opened["price_points"]

    listed = _market_post(
        client, "/market/list", seller, "poor-list-1",
        {"inventory_id": inventory_id, "price_points": 200},
    )
    assert listed.status_code == 200, listed.text
    listing_id = listed.json()["listing_id"]

    denied = _market_post(
        client, "/market/buy", buyer, "poor-buy-1", {"listing_id": listing_id},
    )
    assert denied.status_code == 402, denied.text
    assert denied.json()["code"] == "ECO_POINTS_INSUFFICIENT"
    assert client.get("/api/eco/wallet", headers=buyer["headers"]).json()["points"] == 50
    assert client.get("/api/eco/wallet", headers=seller["headers"]).json()["points"] == seller_points
    assert len(client.get("/api/v1/rift/economy/market").json()["listings"]) == 1
    assert client.get("/api/v1/rift/economy/inventory", headers=seller["headers"]).json()["items"][0]["listed"] is True
    assert client.get("/api/v1/rift/economy/inventory", headers=buyer["headers"]).json()["count"] == 0
    assert _count(client, "SELECT COUNT(*) FROM eco_wallet_ledger WHERE kind IN ('market_buy','market_sell')") == 0
    assert _count(client, "SELECT COUNT(*) FROM rift_audit WHERE action IN ('market_bought','market_sold')") == 0
    assert _count(client, "SELECT COUNT(*) FROM rift_market_actions WHERE action='buy'") == 0
    with sqlite3.connect(_db_path(client)) as connection:
        row = connection.execute(
            "SELECT status, buyer_user_id, active_inventory_id FROM rift_market_listings WHERE id=?",
            (listing_id,),
        ).fetchone()
        assert row == ("active", "", inventory_id)
        assert connection.execute(
            "SELECT user_id FROM rift_inventory WHERE id=?", (inventory_id,)
        ).fetchone()[0] == seller["user_id"]

