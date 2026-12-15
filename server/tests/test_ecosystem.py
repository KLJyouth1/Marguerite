"""生态市场（ecosystem）端到端契约测试。

覆盖：目录、协议同意、下单/许可、桌面同步、退款、积分结算/兑换、反作弊与后台审核。
"""
from __future__ import annotations

import sqlite3

from app.billing import accounts as billing_accounts

PASSWORD = "correct horse battery"


def _register(client, email: str = "eco-buyer@example.com") -> dict:
    """注册或登录并绑定 CSRF：同一测试内可反复切换身份。"""
    agreements = [
        {"code": item["code"], "version": item["version"]}
        for item in client.get("/api/eco/agreements?context=register").json()["items"]
    ]
    response = client.post("/api/v1/auth/register", json={
        "email": email, "password": PASSWORD, "org_name": "Eco Buyer Org",
        "device_name": "pytest", "agreements": agreements,
    })
    if response.status_code == 409:
        return _login(client, email)
    assert response.status_code == 201, response.text
    payload = response.json()
    # Cookie 会话的写接口现在要求 X-CSRF-Token；Bearer（后台）不适用。
    client.headers["X-CSRF-Token"] = payload["csrf_token"]
    return payload


def _login(client, email: str) -> dict:
    response = client.post("/api/v1/auth/login", json={
        "email": email, "password": PASSWORD, "device_name": "pytest",
    })
    assert response.status_code == 200, response.text
    payload = response.json()
    client.headers["X-CSRF-Token"] = payload["csrf_token"]
    return payload


def _agreements(client, context: str) -> list[dict]:
    response = client.get(f"/api/eco/agreements?context={context}")
    assert response.status_code == 200, response.text
    return response.json()["items"]


def _accept(client, context: str) -> list[dict]:
    items = _agreements(client, context)
    response = client.post("/api/eco/agreements/accept", json={
        "context": context,
        "agreements": [{"code": item["code"], "version": item["version"]} for item in items],
    })
    assert response.status_code == 200, response.text
    return response.json()["accepted"]


def _publish(
    client, auth_headers, *, kind: str, title: str, price_cents: int = 4900,
    creator_email: str = "eco-fixture-creator@example.com",
) -> dict:
    """走真实创作者链路自建商品；发布者与买家必须是不同账户。

    自购已被服务端禁止（ECO_SELF_PURCHASE_FORBIDDEN），所以这里显式切到
    创作者会话发布，调用方随后用 `_register(client, buyer_email)` 切回买家。
    """
    _register(client, creator_email)
    accepted = _accept(client, "publish")
    created = client.post("/api/eco/listings", json={
        "kind": kind,
        "title": title,
        "summary": f"用于 {kind} 链路测试的商品",
        "external_url": f"https://fixtures.marguerite.test/{kind}/{title}.zip",
        "pricing_model": "one_time" if price_cents else "free",
        "price_cents": price_cents,
        "version": "1.0.0",
        "agreements": [{"code": item["code"], "version": item["version"]} for item in accepted],
    })
    assert created.status_code == 201, created.text
    listing_id = created.json()["id"]
    submitted = client.post(f"/api/eco/listings/{listing_id}/submit")
    assert submitted.status_code == 200, submitted.text
    approved = client.post(
        f"/api/eco/admin/listings/{listing_id}/review",
        headers=auth_headers, json={"decision": "approve", "reason": "fixture"},
    )
    assert approved.status_code == 200, approved.text
    detail = client.get(f"/api/eco/listings/{listing_id}")
    assert detail.status_code == 200, detail.text
    return detail.json()


def test_registration_requires_agreements_and_records_evidence(client):
    database = client.app.state.settings.database_url.removeprefix("sqlite:///")
    blocked = client.post("/api/v1/auth/register", json={
        "email": "no-consent@example.com", "password": PASSWORD, "org_name": "No Consent",
        "device_name": "pytest",
    })
    assert blocked.status_code == 428, blocked.text
    assert blocked.json()["code"] == "ECO_AGREEMENTS_REQUIRED"
    with sqlite3.connect(database) as connection:
        assert connection.execute(
            "SELECT COUNT(*) FROM mt_users WHERE email=?", ("no-consent@example.com",)
        ).fetchone()[0] == 0
        assert connection.execute(
            "SELECT COUNT(*) FROM eco_agreement_acceptances WHERE email=?",
            ("no-consent@example.com",),
        ).fetchone()[0] == 0

    _register(client, "with-consent@example.com")
    with sqlite3.connect(database) as connection:
        codes = {
            row[0]
            for row in connection.execute(
                "SELECT agreement_code FROM eco_agreement_acceptances WHERE email=?",
                ("with-consent@example.com",),
            )
        }
    assert codes == {"user", "privacy"}


def test_catalog_and_bootstrap(client, auth_headers):
    _register(client, "eco-catalog@example.com")
    bootstrap = client.get("/api/eco/bootstrap")
    assert bootstrap.status_code == 200, bootstrap.text
    baseline = bootstrap.json()
    # 迁移会写入四件编辑精选（三件免费作品 + 一个源码包）；这里只验证真实目录基线。
    assert baseline["stats"]["listings"] == 4
    assert {item["code"] for item in baseline["kinds"]} == {"work", "design"}
    assert baseline["rights"]["default_devices"] == 3
    assert all(item["sales_count"] == 0 and item["rating_count"] == 0 for item in baseline["featured"])

    _publish(client, auth_headers, kind="skill", title="目录测试技能")
    _publish(client, auth_headers, kind="game", title="目录测试游戏")

    data = client.get("/api/eco/bootstrap").json()
    assert data["stats"]["listings"] == 6
    assert {item["code"] for item in data["kinds"]} == {"skill", "game", "work", "design"}

    catalog = client.get("/api/eco/catalog?kind=game&page_size=10")
    assert catalog.status_code == 200, catalog.text
    items = catalog.json()["items"]
    assert len(items) == 1
    assert all(item["kind"] == "game" for item in items)

    detail = client.get(f"/api/eco/listings/{items[0]['id']}")
    assert detail.status_code == 200, detail.text
    assert detail.json()["external_url"].startswith("https://")


def test_purchase_requires_current_agreements_and_issues_install_plan(client, auth_headers):
    _register(client)
    _publish(client, auth_headers, kind="skill", title="购买链路技能")
    _register(client)
    status = client.get("/api/eco/agreements/status?context=purchase")
    assert status.status_code == 200, status.text
    assert status.json()["complete"] is False

    listing = client.get("/api/eco/catalog?kind=skill&page_size=10").json()["items"][0]
    blocked = client.post("/api/eco/orders", json={
        "listing_id": listing["id"], "agreements": [],
    })
    assert blocked.status_code == 428, blocked.text
    assert blocked.json()["code"] == "ECO_AGREEMENTS_REQUIRED"

    accepted = _accept(client, "purchase")
    assert len(accepted) == 5
    status = client.get("/api/eco/agreements/status?context=purchase").json()
    assert status["complete"] is True

    order = client.post("/api/eco/orders", json={
        "listing_id": listing["id"],
        "idempotency_key": "eco-test-1",
        "agreements": [{"code": item["code"], "version": item["version"]} for item in accepted],
    })
    assert order.status_code == 201, order.text
    order_id = order.json()["order"]["id"]

    paid = client.post(f"/api/eco/orders/{order_id}/pay", json={"provider": "sandbox"})
    assert paid.status_code == 200, paid.text
    entitlement = paid.json()["entitlement"]
    assert entitlement["status"] == "active"
    assert entitlement["license_key"].startswith("MGECO-")
    assert entitlement["install_plan"]["mode"] == "install"
    assert entitlement["install_plan"]["desktop_command"] == "market.install_url"

    sync = client.get("/api/eco/desktop/sync")
    assert sync.status_code == 200, sync.text
    assert len(sync.json()["install_queue"]) == 1
    assert sync.json()["install_queue"][0]["auto_enable"] is True


def test_refund_revokes_license(client, auth_headers):
    _register(client, "eco-refund@example.com")
    _publish(client, auth_headers, kind="game", title="退款链路游戏")
    _register(client, "eco-refund@example.com")
    accepted = _accept(client, "purchase")
    listing = client.get("/api/eco/catalog?kind=game&page_size=10").json()["items"][0]
    order = client.post("/api/eco/orders", json={
        "listing_id": listing["id"],
        "agreements": [{"code": item["code"], "version": item["version"]} for item in accepted],
    }).json()["order"]
    paid = client.post(f"/api/eco/orders/{order['id']}/pay", json={"provider": "sandbox"})
    assert paid.status_code == 200, paid.text
    refunded = client.post(f"/api/eco/orders/{order['id']}/refund", json={"reason": "不适用"})
    assert refunded.status_code == 200, refunded.text
    assert refunded.json()["status"] == "refunded"
    purchases = client.get("/api/eco/purchases").json()["items"]
    assert purchases[0]["status"] == "revoked"


def test_points_entry_settlement_exchange_and_anti_cheat(client):
    _register(client, "eco-player@example.com")
    accepted = _accept(client, "game")
    enter = client.post("/api/eco/games/enter", json={
        "map": "desert", "tier": "scout",
        "agreements": [{"code": item["code"], "version": item["version"]} for item in accepted],
    })
    assert enter.status_code == 201, enter.text
    run_id = enter.json()["run_id"]
    settled = client.post("/api/eco/games/settle", json={
        "run_id": run_id, "proof": enter.json()["proof"],
        "kills": 10, "headshots": 2, "loot_value": 5000,
        "duration_seconds": 300, "extracted": True, "integrity_score": 98,
    })
    assert settled.status_code == 200, settled.text
    assert settled.json()["result"] == "settled"
    assert settled.json()["points_awarded"] > 0
    duplicate = client.post("/api/eco/games/settle", json={
        "run_id": run_id, "proof": enter.json()["proof"], "kills": 10, "headshots": 2,
        "loot_value": 5000, "duration_seconds": 300, "extracted": True, "integrity_score": 98,
    })
    assert duplicate.status_code == 409, duplicate.text

    # 积分不能兑回余额：请求模型直接拒绝旧方向。
    retired = client.post("/api/eco/wallet/exchange", json={
        "direction": "points_to_credits", "amount": 50,
    })
    assert retired.status_code == 422, retired.text

    # 余额购买积分扣的是站点组织余额；测试用真实充值入账，再走公开接口。
    wallet = client.get("/api/eco/wallet").json()
    assert wallet["rates"]["points_redeemable"] is False
    assert "points_to_credits" not in wallet["rates"]
    database = client.app.state.settings.database_url.removeprefix("sqlite:///")
    with sqlite3.connect(database) as connection:
        connection.row_factory = sqlite3.Row
        user_id = connection.execute(
            "SELECT id FROM mt_users WHERE email=?", ("eco-player@example.com",)
        ).fetchone()[0]
        org_id = connection.execute(
            "SELECT org_id FROM mt_memberships WHERE user_id=? LIMIT 1", (user_id,)
        ).fetchone()[0]
        billing_accounts.topup(
            connection, org_id=org_id, amount_minor=10000,
            idempotency_key="test-points-seed", actor_type="admin", actor_id=user_id,
            memo="测试购买积分余额",
        )
        connection.commit()

    too_small = client.post("/api/eco/wallet/exchange", json={
        "direction": "credits_to_points", "amount": 50,
    })
    assert too_small.status_code == 422, too_small.text

    exchange = client.post("/api/eco/wallet/exchange", json={
        "direction": "credits_to_points", "amount": 100, "idempotency_key": "eco-exchange-1",
    })
    assert exchange.status_code == 200, exchange.text
    assert exchange.json()["received_points"] == 100
    replay = client.post("/api/eco/wallet/exchange", json={
        "direction": "credits_to_points", "amount": 100, "idempotency_key": "eco-exchange-1",
    })
    assert replay.status_code == 200, replay.text
    assert replay.json()["idempotent"] is True
    assert replay.json()["received_points"] == 100
    conflict = client.post("/api/eco/wallet/exchange", json={
        "direction": "credits_to_points", "amount": 200, "idempotency_key": "eco-exchange-1",
    })
    assert conflict.status_code == 409, conflict.text

    # 单局时长过短却高击杀：必须判为异常，收益为 0。
    enter = client.post("/api/eco/games/enter", json={
        "map": "desert", "tier": "scout",
        "agreements": [{"code": item["code"], "version": item["version"]} for item in accepted],
    }).json()
    bad_proof = client.post("/api/eco/games/settle", json={
        "run_id": enter["run_id"], "proof": "not-the-run-token",
        "kills": 20, "headshots": 20, "loot_value": 999999,
        "duration_seconds": 10, "extracted": True, "integrity_score": 99,
    })
    assert bad_proof.status_code == 403, bad_proof.text
    flagged = client.post("/api/eco/games/settle", json={
        "run_id": enter["run_id"], "proof": enter["proof"],
        "kills": 20, "headshots": 20, "loot_value": 999999,
        "duration_seconds": 10, "extracted": True, "integrity_score": 99,
    })
    assert flagged.status_code == 200, flagged.text
    assert flagged.json()["result"] == "flagged"
    assert flagged.json()["points_awarded"] == 0
    assert "DURATION_TOO_SHORT" in flagged.json()["flags"]


def test_member_cannot_spend_org_wallet_but_owner_can(client, auth_headers):
    owner = _register(client, "eco-owner-wallet@example.com")
    owner_org = owner["memberships"][0]["org_id"]
    member_email = "eco-member-wallet@example.com"
    database = client.app.state.settings.database_url.removeprefix("sqlite:///")
    from app.multitenant.auth import hash_password
    from app.multitenant.util import now_ms

    at = now_ms()
    with sqlite3.connect(database) as connection:
        connection.execute(
            "INSERT INTO mt_users(id,email,password_hash,email_verified_at_ms,status,"
            "created_at_ms,updated_at_ms) VALUES('u-eco-member-wallet',?,?,?,'active',?,?)",
            (member_email, hash_password(PASSWORD), at, at, at),
        )
        connection.commit()
    invited = client.post(f"/api/v1/orgs/{owner_org}/members", json={
        "email": member_email, "role": "member",
    })
    assert invited.status_code == 201, invited.text

    # 直接给组织账户入账，隔离余额不足与角色校验两个失败条件。
    with sqlite3.connect(database) as connection:
        billing_accounts.ensure_org_account(connection, owner_org, at_ms=at)
        connection.execute(
            "UPDATE mt_accounts SET balance_minor=100000 WHERE org_id=? AND owner_type='org'",
            (owner_org,),
        )
        connection.commit()

    _login(client, member_email)
    blocked = client.post("/api/eco/wallet/exchange", json={
        "direction": "credits_to_points", "amount": 100,
        "idempotency_key": "member-exchange-denied",
    })
    assert blocked.status_code == 403, blocked.text
    assert blocked.json()["code"] == "ECO_FINANCE_ADMIN_REQUIRED"

    _publish(client, auth_headers, kind="skill", title="成员余额支付守卫", price_cents=100)
    _login(client, member_email)
    accepted = _accept(client, "purchase")
    listing = client.get("/api/eco/catalog?kind=skill&page_size=10").json()["items"][0]
    order = client.post("/api/eco/orders", json={
        "listing_id": listing["id"],
        "agreements": [{"code": item["code"], "version": item["version"]} for item in accepted],
    })
    assert order.status_code == 201, order.text
    order_id = order.json()["order"]["id"]
    denied_pay = client.post(f"/api/eco/orders/{order_id}/pay", json={"provider": "wallet"})
    assert denied_pay.status_code == 403, denied_pay.text
    assert denied_pay.json()["code"] == "ECO_FINANCE_ADMIN_REQUIRED"

    # 订单归属仍是 member 本人；另建 owner 自己的订单验证允许的资金写入。
    owner_session = _login(client, "eco-owner-wallet@example.com")
    client.headers["X-CSRF-Token"] = owner_session["csrf_token"]
    # owner 尚未同意过该商品的购买协议，先补协议再下单。
    owner_accepted = _accept(client, "purchase")
    owner_order = client.post("/api/eco/orders", json={
        "listing_id": listing["id"],
        "agreements": [{"code": item["code"], "version": item["version"]} for item in owner_accepted],
    })
    assert owner_order.status_code == 201, owner_order.text
    owner_order_id = owner_order.json()["order"]["id"]
    owner_pay = client.post(f"/api/eco/orders/{owner_order_id}/pay", json={"provider": "wallet"})
    assert owner_pay.status_code == 200, owner_pay.text
    assert owner_pay.json()["order"]["status"] == "paid"


def test_multi_org_finance_requires_explicit_choice_and_allows_second_owner_org(client):
    owner = _register(client, "eco-multi-owner@example.com")
    first_org = owner["memberships"][0]["org_id"]
    user_id = owner["user"]["id"]
    database = client.app.state.settings.database_url.removeprefix("sqlite:///")
    from app.multitenant.util import now_ms

    at = now_ms()
    second_org = "org-eco-second-finance"
    client.get("/api/eco/wallet")  # 先创建该用户的 eco_wallets 行。
    with sqlite3.connect(database) as connection:
        connection.execute(
            "INSERT INTO mt_orgs(id,name,status,created_at_ms,updated_at_ms) "
            "VALUES(?,?, 'active',?,?)", (second_org, "Second Finance Org", at, at)
        )
        # 第一个组织降为 member；用户在第二个组织仍是 owner。
        connection.execute(
            "UPDATE mt_memberships SET role='member' WHERE org_id=? AND user_id=?",
            (first_org, user_id),
        )
        connection.execute(
            "INSERT INTO mt_memberships(org_id,user_id,role,created_at_ms) "
            "VALUES(?,?,'owner',?)", (second_org, user_id, at)
        )
        billing_accounts.ensure_org_account(connection, second_org, at_ms=at)
        connection.execute(
            "UPDATE mt_accounts SET balance_minor=100000 WHERE org_id=? AND owner_type='org'",
            (second_org,),
        )
        connection.commit()

    # 两个组织都是 owner/admin 时，未选择必须明确要求 org_id，而不是猜第一个。
    with sqlite3.connect(database) as connection:
        connection.execute(
            "UPDATE mt_memberships SET role='owner' WHERE org_id=? AND user_id=?",
            (first_org, user_id),
        )
        connection.commit()
    unselected = client.post("/api/eco/wallet/exchange", json={
        "direction": "credits_to_points", "amount": 100,
        "idempotency_key": "multi-org-unselected",
    })
    assert unselected.status_code == 409, unselected.text
    assert unselected.json()["code"] == "ECO_ORG_ID_REQUIRED"

    with sqlite3.connect(database) as connection:
        connection.execute(
            "UPDATE mt_memberships SET role='member' WHERE org_id=? AND user_id=?",
            (first_org, user_id),
        )
        connection.commit()
    selected = client.post("/api/eco/wallet/exchange", json={
        "direction": "credits_to_points", "amount": 100,
        "idempotency_key": "multi-org-selected", "org_id": second_org,
    })
    assert selected.status_code == 200, selected.text
    with sqlite3.connect(database) as connection:
        balance = connection.execute(
            "SELECT balance_minor FROM mt_accounts WHERE org_id=? AND owner_type='org'",
            (second_org,),
        ).fetchone()[0]
    assert balance == 99900


def test_creator_submit_and_admin_review(client, auth_headers):
    _register(client, "eco-creator@example.com")
    accepted = _accept(client, "publish")
    created = client.post("/api/eco/listings", json={
        "kind": "theme",
        "title": "测试主题",
        "summary": "用于审核链路的测试主题",
        "external_url": "https://example.com/theme.zip",
        "pricing_model": "one_time",
        "price_cents": 9900,
        "version": "1.0.0",
        "sha256": "a" * 64,
        "agreements": [{"code": item["code"], "version": item["version"]} for item in accepted],
    })
    assert created.status_code == 201, created.text
    listing_id = created.json()["id"]
    assert created.json()["status"] == "pending_review"

    submitted = client.post(f"/api/eco/listings/{listing_id}/submit")
    assert submitted.status_code == 200, submitted.text

    queue = client.get("/api/eco/admin/queue", headers=auth_headers)
    assert queue.status_code == 200, queue.text
    assert any(item["id"] == listing_id for item in queue.json()["items"])

    approved = client.post(
        f"/api/eco/admin/listings/{listing_id}/review",
        headers=auth_headers, json={"decision": "approve", "reason": "ok"},
    )
    assert approved.status_code == 200, approved.text
    assert approved.json()["status"] == "active"


# ---------------------------------------------------------------------------
# 资金与真实性守卫：白拿、自购、自评、重复评价、退款回写、CSRF
# ---------------------------------------------------------------------------

def _create_paid(client, listing_id: str, provider: str = "sandbox"):
    accepted = _accept(client, "purchase")
    order = client.post("/api/eco/orders", json={
        "listing_id": listing_id,
        "agreements": [{"code": item["code"], "version": item["version"]} for item in accepted],
    })
    assert order.status_code == 201, order.text
    order_id = order.json()["order"]["id"]
    paid = client.post(f"/api/eco/orders/{order_id}/pay", json={"provider": provider})
    return order_id, paid


def _counts(client, listing_id: str) -> tuple[int, int]:
    database = client.app.state.settings.database_url.removeprefix("sqlite:///")
    with sqlite3.connect(database) as connection:
        listing = connection.execute(
            "SELECT sales_count, creator_id FROM eco_listings WHERE id=?", (listing_id,)
        ).fetchone()
        creator = connection.execute(
            "SELECT sales_count FROM eco_creators WHERE id=?", (listing[1],)
        ).fetchone()
    return int(listing[0]), int(creator[0])


def test_paid_order_cannot_be_settled_with_free_provider(client, auth_headers):
    _register(client, "eco-free@example.com")
    _publish(client, auth_headers, kind="skill", title="免费渠道守卫技能", price_cents=4900)
    _register(client, "eco-free@example.com")
    listing = client.get("/api/eco/catalog?kind=skill&page_size=10").json()["items"][0]
    accepted = _accept(client, "purchase")
    order = client.post("/api/eco/orders", json={
        "listing_id": listing["id"],
        "agreements": [{"code": item["code"], "version": item["version"]} for item in accepted],
    }).json()["order"]
    hijack = client.post(f"/api/eco/orders/{order['id']}/pay", json={"provider": "free"})
    assert hijack.status_code in (403, 422), hijack.text
    still = client.get("/api/eco/purchases").json()["items"]
    assert all(item["listing_id"] != listing["id"] for item in still)


def test_self_purchase_is_rejected(client, auth_headers):
    _register(client, "eco-selfbuy@example.com")
    accepted = _accept(client, "publish")
    created = client.post("/api/eco/listings", json={
        "kind": "theme",
        "title": "自购守卫主题",
        "summary": "作者不能买自己的商品",
        "external_url": "https://fixtures.marguerite.test/theme/self-buy.zip",
        "pricing_model": "one_time",
        "price_cents": 9900,
        "version": "1.0.0",
        "agreements": [{"code": item["code"], "version": item["version"]} for item in accepted],
    })
    assert created.status_code == 201, created.text
    listing_id = created.json()["id"]
    client.post(f"/api/eco/listings/{listing_id}/submit")
    client.post(
        f"/api/eco/admin/listings/{listing_id}/review",
        headers=auth_headers, json={"decision": "approve", "reason": "fixture"},
    )
    purchase = _accept(client, "purchase")
    blocked = client.post("/api/eco/orders", json={
        "listing_id": listing_id,
        "agreements": [{"code": item["code"], "version": item["version"]} for item in purchase],
    })
    assert blocked.status_code == 403, blocked.text
    assert blocked.json()["code"] == "ECO_SELF_PURCHASE_FORBIDDEN"
    assert _counts(client, listing_id) == (0, 0)


def test_dev_cannot_review_own_listing(client, auth_headers):
    _register(client, "eco-selfreview@example.com")
    accepted = _accept(client, "publish")
    created = client.post("/api/eco/listings", json={
        "kind": "prompt",
        "title": "自评守卫提示词",
        "summary": "作者不能给自己打分",
        "external_url": "https://fixtures.marguerite.test/prompt/self-review.zip",
        "pricing_model": "free",
        "price_cents": 0,
        "version": "1.0.0",
        "agreements": [{"code": item["code"], "version": item["version"]} for item in accepted],
    })
    listing_id = created.json()["id"]
    client.post(f"/api/eco/listings/{listing_id}/submit")
    client.post(
        f"/api/eco/admin/listings/{listing_id}/review",
        headers=auth_headers, json={"decision": "approve", "reason": "fixture"},
    )
    blocked = client.post("/api/eco/reviews", json={
        "listing_id": listing_id, "rating": 5, "body": "自己的作品真好",
    })
    assert blocked.status_code == 403, blocked.text
    assert blocked.json()["code"] == "ECO_SELF_REVIEW_FORBIDDEN"


def test_review_requires_own_paid_order_and_is_unique(client, auth_headers):
    _register(client, "eco-review@example.com")
    _publish(client, auth_headers, kind="skill", title="评价链路技能", price_cents=4900)
    _register(client, "eco-review@example.com")
    listing = client.get("/api/eco/catalog?kind=skill&page_size=10").json()["items"][0]
    order_id, paid = _create_paid(client, listing["id"])
    assert paid.status_code == 200, paid.text

    forged = client.post("/api/eco/reviews", json={
        "listing_id": listing["id"], "order_id": "eord_forged", "rating": 5, "body": "刷分",
    })
    assert forged.status_code == 403, forged.text
    assert forged.json()["code"] == "ECO_REVIEW_PURCHASE_REQUIRED"

    first = client.post("/api/eco/reviews", json={
        "listing_id": listing["id"], "order_id": order_id, "rating": 5, "body": "确实好用",
    })
    assert first.status_code == 201, first.text
    duplicate = client.post("/api/eco/reviews", json={
        "listing_id": listing["id"], "order_id": order_id, "rating": 5, "body": "再刷一次",
    })
    assert duplicate.status_code == 409, duplicate.text
    assert duplicate.json()["code"] == "ECO_REVIEW_DUPLICATE"


def test_refund_reverts_listing_and_creator_sales(client, auth_headers):
    _register(client, "eco-refund-count@example.com")
    _publish(client, auth_headers, kind="skill", title="退款计数技能", price_cents=4900)
    _register(client, "eco-refund-count@example.com")
    listing = client.get("/api/eco/catalog?kind=skill&page_size=10").json()["items"][0]
    order_id, paid = _create_paid(client, listing["id"])
    assert paid.status_code == 200, paid.text
    assert _counts(client, listing["id"]) == (1, 1)

    refunded = client.post(f"/api/eco/orders/{order_id}/refund", json={"reason": "不适用"})
    assert refunded.status_code == 200, refunded.text
    assert _counts(client, listing["id"]) == (0, 0)

    payouts = client.get("/api/eco/admin/payouts", headers=auth_headers).json()["items"]
    assert all(item["gross_cents"] == 0 for item in payouts)


def test_wallet_refund_uses_original_org_for_legacy_order(client, auth_headers):
    email = "eco-legacy-refund-org@example.com"
    identity = _register(client, email)
    org_id = identity["memberships"][0]["org_id"]
    _publish(client, auth_headers, kind="skill", title="历史订单退款组织", price_cents=100)
    _register(client, email)
    listing = client.get("/api/eco/catalog?kind=skill&page_size=10").json()["items"][0]
    database = client.app.state.settings.database_url.removeprefix("sqlite:///")
    from app.multitenant.util import now_ms
    with sqlite3.connect(database) as connection:
        billing_accounts.ensure_org_account(connection, org_id, at_ms=now_ms())
        connection.execute(
            "UPDATE mt_accounts SET balance_minor=100000 WHERE org_id=? AND owner_type='org'",
            (org_id,),
        )
        connection.commit()
    order_id, paid = _create_paid(client, listing["id"], provider="wallet")
    assert paid.status_code == 200, paid.text
    with sqlite3.connect(database) as connection:
        # 模拟升级前的历史订单：payment_org_id 尚未记录，但原扣款账本仍在。
        connection.execute("UPDATE eco_orders SET payment_org_id='' WHERE id=?", (order_id,))
        connection.commit()
    refunded = client.post(f"/api/eco/orders/{order_id}/refund", json={"reason": "历史订单退款"})
    assert refunded.status_code == 200, refunded.text
    with sqlite3.connect(database) as connection:
        credit_org = connection.execute(
            "SELECT org_id FROM mt_ledger_entries WHERE source_type='eco_order_refund' "
            "AND source_id=? AND org_id IS NOT NULL",
            (order_id,),
        ).fetchone()[0]
    assert credit_org == org_id


def test_wallet_refund_with_unverifiable_org_stops_before_state_change(client, auth_headers):
    email = "eco-unknown-refund-org@example.com"
    identity = _register(client, email)
    org_id = identity["memberships"][0]["org_id"]
    _publish(client, auth_headers, kind="skill", title="无法确认退款组织", price_cents=100)
    _register(client, email)
    listing = client.get("/api/eco/catalog?kind=skill&page_size=10").json()["items"][0]
    database = client.app.state.settings.database_url.removeprefix("sqlite:///")
    from app.multitenant.util import now_ms
    with sqlite3.connect(database) as connection:
        billing_accounts.ensure_org_account(connection, org_id, at_ms=now_ms())
        connection.execute(
            "UPDATE mt_accounts SET balance_minor=100000 WHERE org_id=? AND owner_type='org'",
            (org_id,),
        )
        connection.commit()
    order_id, paid = _create_paid(client, listing["id"], provider="wallet")
    assert paid.status_code == 200, paid.text
    with sqlite3.connect(database) as connection:
        connection.execute("UPDATE eco_orders SET payment_org_id='' WHERE id=?", (order_id,))
        # 仅测试库中移除可核实来源；append-only 触发器先临时关闭。
        connection.execute("DROP TRIGGER IF EXISTS mt_ledger_entries_no_update")
        connection.execute("DROP TRIGGER IF EXISTS mt_ledger_entries_no_delete")
        connection.execute("DELETE FROM mt_ledger_entries WHERE source_id=?", (order_id,))
        connection.commit()
    blocked = client.post(f"/api/eco/orders/{order_id}/refund", json={"reason": "无法确认原组织"})
    assert blocked.status_code == 409, blocked.text
    assert blocked.json()["code"] == "ECO_REFUND_ORG_UNKNOWN"
    with sqlite3.connect(database) as connection:
        status = connection.execute("SELECT status FROM eco_orders WHERE id=?", (order_id,)).fetchone()[0]
        entitlement_status = connection.execute(
            "SELECT status FROM eco_entitlements WHERE order_id=?", (order_id,)
        ).fetchone()[0]
    assert status == "paid"
    assert entitlement_status == "active"


def test_cookie_write_requires_csrf(client):
    _register(client, "eco-csrf@example.com")
    items = _agreements(client, "purchase")
    body = {
        "context": "purchase",
        "agreements": [{"code": item["code"], "version": item["version"]} for item in items],
    }
    token = client.headers.pop("X-CSRF-Token")
    try:
        blocked = client.post("/api/eco/agreements/accept", json=body)
        assert blocked.status_code == 403, blocked.text
        assert blocked.json()["code"] == "CSRF_REQUIRED"
    finally:
        client.headers["X-CSRF-Token"] = token
    allowed = client.post("/api/eco/agreements/accept", json=body)
    assert allowed.status_code == 200, allowed.text


def test_economy_settings_admin_requires_spread(client, auth_headers):
    got = client.get("/api/admin/ecosystem/economy", headers=auth_headers)
    assert got.status_code == 200, got.text
    current = got.json()["settings"]
    assert got.json()["preview"]["points_redeemable"] is False
    assert "points_to_credit_bps" not in current
    keys = [
        "points_per_cny", "credit_to_points_bps",
        "exchange_min_credits_cents", "daily_exchange_cap_credits_cents",
        "exchange_daily_operations", "game_daily_earn_cap_points",
        "game_max_points_per_run_multiplier", "game_max_points_per_run_flat",
        "game_credit_award_bps", "game_min_duration_seconds",
        "game_max_kill_rate_per_min", "game_max_loot_per_kill",
        "game_max_kills", "game_max_duration_seconds", "game_max_loot_value",
    ]
    payload = {key: current[key] for key in keys}
    # 旧双向字段必须被拒绝，不能静默写回数据库。
    retired = client.put("/api/admin/ecosystem/economy", headers=auth_headers,
                         json={**payload, "points_to_credit_bps": 10000})
    assert retired.status_code == 422, retired.text

    payload["credit_to_points_bps"] = 7000
    ok = client.put("/api/admin/ecosystem/economy", headers=auth_headers, json=payload)
    assert ok.status_code == 200, ok.text
    assert ok.json()["settings"]["credit_to_points_bps"] == 7000
    assert ok.json()["preview"]["points_for_100_cents"] == 70


def test_production_rejects_sandbox_payment(client, auth_headers, monkeypatch):
    from app.ecosystem import service as eco_service

    _register(client, "eco-prod@example.com")
    _publish(client, auth_headers, kind="skill", title="生产沙箱守卫技能", price_cents=4900)
    _register(client, "eco-prod@example.com")
    listing = client.get("/api/eco/catalog?kind=skill&page_size=10").json()["items"][0]
    accepted = _accept(client, "purchase")
    order = client.post("/api/eco/orders", json={
        "listing_id": listing["id"],
        "agreements": [{"code": item["code"], "version": item["version"]} for item in accepted],
    }).json()["order"]
    monkeypatch.setattr(eco_service, "production_mode", lambda: True)
    blocked = client.post(f"/api/eco/orders/{order['id']}/pay", json={"provider": "sandbox"})
    assert blocked.status_code == 403, blocked.text
    assert blocked.json()["code"] == "ECO_SANDBOX_FORBIDDEN"
