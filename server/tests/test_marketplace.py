"""玛格丽特市场（marketplace）关键链路契约测试。

该模块此前 3212 行 / 39 个端点 / 18 张表 **零测试覆盖**。本文件锁住最要紧的
几条业务红线，任何一条被改坏都必须在这里红：

1. 上传者登记只返回一次令牌；
2. 五份强制协议（安全 / 知识产权 / 原创 / 转载 / 解释权）未签齐时**不许提审**；
3. 备案材料**一次性**，重复提交必须 409，不能静默覆盖；
4. 商品必须 草稿 → 提审 → 审核通过 → 上架 才可购买；
5. 下单幂等（同一 idempotency_key 只产生一单）；
6. 支付后同时产出：许可、赠品额度、模型解锁；
7. 设备激活发许可令牌与桌面同步令牌，验签可用；
8. 退款必须撤销许可与模型解锁（不能「退了还能用」）。
"""
from __future__ import annotations

import io
import json

import pytest
import zipfile

ADMIN = "Bearer test-admin-token"
BUYER = "buyer@example.invalid"
DEVICE = "device-fingerprint-0001"


def _auth(token: str) -> dict[str, str]:
    return {"Authorization": f"Bearer {token}"}


def _zip_bytes() -> bytes:
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w") as archive:
        archive.writestr("manifest.json", json.dumps({"name": "bundle"}))
    return buffer.getvalue()


@pytest.fixture()
def author(client):
    """登记一个第三方上传者，返回 (author_id, author_token)。"""
    response = client.post(
        "/api/market/authors",
        json={
            "kind": "individual",
            "display_name": "独立开发者",
            "legal_name": "张三",
            "contact_email": "author@example.invalid",
            "id_type": "id_card",
            "id_last4": "1234",
            "payout_ref": "alipay:zhangsan",
        },
    )
    assert response.status_code == 201, response.text
    body = response.json()
    return body["id"], body["author_token"]


def _sign_all_agreements(client, token: str) -> None:
    listing = client.get("/api/market/agreements").json()
    assert listing["required_for_upload"] == ["security", "ip", "original", "repost", "interpretation"]
    for item in listing["items"]:
        signed = client.post(
            "/api/market/authors/agreements/sign",
            headers=_auth(token),
            json={"code": item["code"], "version": item["version"], "signer_name": "张三", "confirmed": True},
        )
        assert signed.status_code == 200, signed.text


def _create_product(client, token: str, slot: str = "skill"):
    response = client.post(
        "/api/market/products",
        headers=_auth(token),
        json={"slot": slot, "title": "自动巡检技能", "summary": "定时巡检并出报告"},
    )
    assert response.status_code == 201, response.text
    return response.json()["id"]


def _upload_version(client, token: str, product_id: str, version: str = "1.0.0"):
    response = client.post(
        f"/api/market/products/{product_id}/versions",
        headers=_auth(token),
        data={"metadata": json.dumps({"version": version, "changelog": "首个版本"})},
        files={"file": ("bundle.zip", _zip_bytes(), "application/zip")},
    )
    assert response.status_code == 201, response.text
    return response.json()


def _file_material(client, token: str, product_id: str, kind: str, filename: str):
    return client.post(
        f"/api/market/products/{product_id}/materials",
        headers=_auth(token),
        data={"kind": kind},
        files={"file": (filename, b"%PDF-1.4 test", "application/pdf")},
    )


def _create_tier(client, token: str, product_id: str):
    response = client.post(
        f"/api/market/products/{product_id}/tiers",
        headers=_auth(token),
        json={
            "code": "std",
            "name": "标准版",
            "price_cents": 9900,
            "share_bps": 7000,
            "features": ["auto.scan"],
            "model_grants": ["deepseek-v4", "claude-opus-4.5"],
            "perks": [
                {"kind": "consumable", "code": "scan_quota", "name": "巡检次数", "quantity": 50},
                {"kind": "entitlement", "code": "private_feed", "name": "私有情报源"},
            ],
        },
    )
    assert response.status_code == 201, response.text
    return response.json()["id"]


def _publish(client, token: str, product_id: str) -> None:
    assert client.post(f"/api/market/products/{product_id}/submit", headers=_auth(token)).status_code == 200
    reviewed = client.post(
        f"/api/market/admin/products/{product_id}/review",
        headers={"Authorization": ADMIN},
        json={"decision": "approve", "note": "材料齐全，安全审计通过"},
    )
    assert reviewed.status_code == 200, reviewed.text
    published = client.post(
        f"/api/market/admin/products/{product_id}/publish", headers={"Authorization": ADMIN}
    )
    assert published.status_code == 200, published.text


def test_author_token_is_returned_once_and_must_be_preserved(client):
    first = client.post(
        "/api/market/authors",
        json={
            "kind": "team",
            "display_name": "作品组",
            "legal_name": "某某工作室",
            "contact_email": "team@example.invalid",
            "payout_ref": "bank:6222",
        },
    )
    assert first.status_code == 201
    body = first.json()
    assert body["author_token"]
    assert body["agreements_required"] == ["security", "ip", "original", "repost", "interpretation"]

    me = client.get("/api/market/authors/me", headers=_auth(body["author_token"]))
    assert me.status_code == 200
    me_body = me.json()
    assert me_body["author"]["id"] == body["id"]
    assert "author_token" not in me_body["author"]
    # 刚登记时五份协议全部未签。
    assert len(me_body["agreements"]) == 5
    assert all(item["signed"] is False for item in me_body["agreements"])


def test_submit_is_blocked_until_all_five_agreements_signed(client, author):
    _, token = author
    product_id = _create_product(client, token)
    _upload_version(client, token, product_id)
    assert _file_material(client, token, product_id, "ip_proof", "proof.pdf").status_code == 201
    assert _file_material(client, token, product_id, "test_report", "report.pdf").status_code == 201

    blocked = client.post(f"/api/market/products/{product_id}/submit", headers=_auth(token))
    assert blocked.status_code == 409
    assert blocked.json()["code"] == "AGREEMENTS_MISSING"
    assert "security" in blocked.json()["error"]


def test_material_can_only_be_filed_once(client, author):
    _, token = author
    product_id = _create_product(client, token)
    assert _file_material(client, token, product_id, "ip_proof", "proof.pdf").status_code == 201
    again = _file_material(client, token, product_id, "ip_proof", "proof-again.pdf")
    assert again.status_code == 409
    assert again.json()["code"] == "MATERIAL_ALREADY_FILED"


def test_submit_requires_slot_specific_materials_for_desktop_source(client, author):
    """二开桌面端源码档必须额外提交「源码权属与全解授权证明」+「官方授权书」。"""
    _, token = author
    product_id = _create_product(client, token, slot="desktop_source")
    _upload_version(client, token, product_id)
    _sign_all_agreements(client, token)
    assert _file_material(client, token, product_id, "ip_proof", "proof.pdf").status_code == 201
    assert _file_material(client, token, product_id, "test_report", "report.pdf").status_code == 201

    blocked = client.post(f"/api/market/products/{product_id}/submit", headers=_auth(token))
    assert blocked.status_code == 409
    assert blocked.json()["code"] == "MATERIALS_MISSING"
    assert "源码权属" in blocked.json()["error"]


def test_unpublished_product_cannot_be_ordered(client, author):
    _, token = author
    product_id = _create_product(client, token)
    tier_id = _create_tier(client, token, product_id)
    response = client.post(
        "/api/market/orders",
        json={"product_id": product_id, "tier_id": tier_id, "buyer_email": BUYER},
    )
    assert response.status_code == 409
    assert response.json()["code"] == "PRODUCT_NOT_PUBLISHED"


def test_full_purchase_grants_license_perks_and_model_unlocks(client, author):
    _, token = author
    product_id = _create_product(client, token)
    tier_id = _create_tier(client, token, product_id)
    _upload_version(client, token, product_id)
    assert _file_material(client, token, product_id, "ip_proof", "proof.pdf").status_code == 201
    assert _file_material(client, token, product_id, "test_report", "report.pdf").status_code == 201
    _sign_all_agreements(client, token)
    _publish(client, token, product_id)

    order = client.post(
        "/api/market/orders",
        json={"product_id": product_id, "tier_id": tier_id, "buyer_email": BUYER, "idempotency_key": "k-1"},
    )
    assert order.status_code == 201, order.text
    order_body = order.json()
    assert order_body["amount_cents"] == 9900
    assert order_body["replayed"] is False

    replayed = client.post(
        "/api/market/orders",
        json={"product_id": product_id, "tier_id": tier_id, "buyer_email": BUYER, "idempotency_key": "k-1"},
    )
    assert replayed.json()["replayed"] is True
    assert replayed.json()["id"] == order_body["id"]

    buyer_headers = _auth(order_body["buyer_token"])
    paid = client.post(
        f"/api/market/orders/{order_body['id']}/pay", json={"provider": "sandbox"},
        headers=buyer_headers,
    )
    assert paid.status_code == 200, paid.text
    body = paid.json()
    assert body["license"]["status"] == "active"
    assert sorted(body["unlocked_models"]) == ["claude-opus-4.5", "deepseek-v4"]
    assert {grant["code"] for grant in body["grants"]} == {"scan_quota", "private_feed"}

    license_id = body["license"]["id"]
    activated = client.post(
        f"/api/market/licenses/{license_id}/activate",
        json={
            "buyer_email": BUYER,
            "device_fingerprint": DEVICE,
            "device_name": "测试机",
            "client_version": "1.0.0",
        },
        headers=buyer_headers,
    )
    assert activated.status_code == 200, activated.text
    activation = activated.json()
    assert activation["license_token"]
    assert activation["desktop_sync_token"]

    verified = client.post(
        "/api/market/licenses/verify",
        json={
            "license_token": activation["license_token"],
            "device_fingerprint": DEVICE,
            "product_id": product_id,
            "client_version": "1.0.0",
        },
    )
    assert verified.status_code == 200, verified.text


def test_refund_revokes_license_and_model_unlocks(client, author):
    _, token = author
    product_id = _create_product(client, token)
    tier_id = _create_tier(client, token, product_id)
    _upload_version(client, token, product_id)
    assert _file_material(client, token, product_id, "ip_proof", "proof.pdf").status_code == 201
    assert _file_material(client, token, product_id, "test_report", "report.pdf").status_code == 201
    _sign_all_agreements(client, token)
    _publish(client, token, product_id)

    order = client.post(
        "/api/market/orders",
        json={"product_id": product_id, "tier_id": tier_id, "buyer_email": BUYER},
    ).json()
    paid = client.post(
        f"/api/market/orders/{order['id']}/pay", json={"provider": "sandbox"},
        headers=_auth(order["buyer_token"]),
    ).json()
    license_id = paid["license"]["id"]

    refunded = client.post(
        f"/api/market/admin/orders/{order['id']}/refund",
        headers={"Authorization": ADMIN},
        json={"reason": "买家七天无理由退款"},
    )
    assert refunded.status_code == 200, refunded.text

    detail = client.get(f"/api/market/admin/products/{product_id}", headers={"Authorization": ADMIN})
    assert detail.status_code == 200
    with __import__("sqlite3").connect(
        client.app.state.settings.database_url.removeprefix("sqlite:///")
    ) as connection:
        status = connection.execute(
            "SELECT status FROM market_licenses WHERE id=?", (license_id,)
        ).fetchone()[0]
        unlocks = connection.execute(
            "SELECT COUNT(*) FROM market_model_unlocks WHERE license_id=? AND revoked_at IS NULL",
            (license_id,),
        ).fetchone()[0]
    assert status == "revoked"
    assert unlocks == 0


def test_catalog_only_lists_published_products(client, author):
    _, token = author
    draft_id = _create_product(client, token)
    assert client.get("/api/market/catalog").json()["items"] == []

    published_id = _create_product(client, token)
    _create_tier(client, token, published_id)
    _upload_version(client, token, published_id)
    assert _file_material(client, token, published_id, "ip_proof", "proof.pdf").status_code == 201
    assert _file_material(client, token, published_id, "test_report", "report.pdf").status_code == 201
    _sign_all_agreements(client, token)
    _publish(client, token, published_id)

    items = client.get("/api/market/catalog").json()["items"]
    ids = {item["id"] for item in items}
    assert published_id in ids
    assert draft_id not in ids


# ---------------------------------------------------------------------------
# 桌面端同步 / 赠品消耗 / 受控下载（这三个端点此前零覆盖，
# 而它们正是「买完桌面端自动解锁」这条最关键的体验）
# ---------------------------------------------------------------------------
def _purchase_and_activate(client, token: str):
    """建商品→建档位→传版本→备案→签协议→提审→审核→上架→下单→支付→激活。"""
    product_id = _create_product(client, token)
    tier_id = _create_tier(client, token, product_id)
    _upload_version(client, token, product_id)
    assert _file_material(client, token, product_id, "ip_proof", "proof.pdf").status_code == 201
    assert _file_material(client, token, product_id, "test_report", "report.pdf").status_code == 201
    _sign_all_agreements(client, token)
    _publish(client, token, product_id)

    order = client.post(
        "/api/market/orders",
        json={"product_id": product_id, "tier_id": tier_id, "buyer_email": BUYER},
    )
    assert order.status_code == 201, order.text
    buyer_headers = _auth(order.json()["buyer_token"])
    paid = client.post(
        f"/api/market/orders/{order.json()['id']}/pay", json={"provider": "sandbox"},
        headers=buyer_headers,
    )
    assert paid.status_code == 200, paid.text
    activation = client.post(
        f"/api/market/licenses/{paid.json()['license']['id']}/activate",
        json={
            "buyer_email": BUYER,
            "device_fingerprint": DEVICE,
            "device_name": "测试机",
            "client_version": "1.0.0",
        },
        headers=buyer_headers,
    )
    assert activation.status_code == 200, activation.text
    return product_id, tier_id, paid.json(), activation.json()


def test_desktop_sync_derives_models_and_gifts_from_purchase(client, author):
    """同步接口的模型可见性必须来自购买产生的解锁记录，不是人工清单。"""
    _, token = author
    product_id, _, _, activation = _purchase_and_activate(client, token)

    synced = client.get(
        "/api/market/desktop/sync",
        params={"client_version": "1.0.0"},
        headers=_auth(activation["desktop_sync_token"]),
    )
    assert synced.status_code == 200, synced.text
    body = synced.json()

    assert {item["product_id"] for item in body["products"]} == {product_id}
    assert {item["id"] for item in body["models"]} == {"claude-opus-4.5", "deepseek-v4"}
    assert {item["code"] for item in body["gifts"]} == {"scan_quota", "private_feed"}
    assert body["source"] == "server-derived"
    assert body["note"] == "模型可见性来自购买产生的解锁记录，不是人工清单"
    assert body["update_policy"]["min_client"]


def test_consumable_gift_decrements_and_refuses_overdraw(client, author):
    _, token = author
    _, _, paid, activation = _purchase_and_activate(client, token)
    sync_token = activation["desktop_sync_token"]
    quota = next(grant for grant in paid["grants"] if grant["code"] == "scan_quota")
    assert quota["remaining"] == 50

    used = client.post(
        f"/api/market/gifts/{quota['id']}/consume",
        json={"quantity": 30, "note": "批量巡检"},
        headers=_auth(sync_token),
    )
    assert used.status_code == 200, used.text
    assert used.json()["remaining"] == 20
    assert used.json()["consumed"] == 30

    overdraw = client.post(
        f"/api/market/gifts/{quota['id']}/consume",
        json={"quantity": 21},
        headers=_auth(sync_token),
    )
    assert overdraw.status_code == 409
    assert overdraw.json()["code"] == "GIFT_INSUFFICIENT"


def test_entitlement_gift_is_not_consumable(client, author):
    _, token = author
    _, _, paid, activation = _purchase_and_activate(client, token)
    feed = next(grant for grant in paid["grants"] if grant["code"] == "private_feed")
    refused = client.post(
        f"/api/market/gifts/{feed['id']}/consume",
        json={"quantity": 1},
        headers=_auth(activation["desktop_sync_token"]),
    )
    assert refused.status_code == 409
    assert refused.json()["code"] == "GIFT_NOT_CONSUMABLE"


def test_download_is_blocked_until_distribution_switch_is_on(client, author):
    """默认 distribution_enabled=0 —— 授权链路可验，但不提供真实二进制分发。"""
    _, token = author
    product_id, _, _, activation = _purchase_and_activate(client, token)

    blocked = client.get(
        f"/api/market/products/{product_id}/download",
        params={"device_fingerprint": DEVICE},
        headers=_auth(activation["license_token"]),
    )
    assert blocked.status_code == 409
    assert blocked.json()["code"] == "MARKET_DISTRIBUTION_DISABLED"

    wrong_device = client.get(
        f"/api/market/products/{product_id}/download",
        params={"device_fingerprint": "another-device-0009"},
        headers=_auth(activation["license_token"]),
    )
    assert wrong_device.status_code == 403
    assert wrong_device.json()["code"] == "LICENSE_DEVICE_MISMATCH"


def test_download_rejects_missing_and_forged_license_token(client, author):
    _, token = author
    product_id, _, _, _ = _purchase_and_activate(client, token)

    missing = client.get(
        f"/api/market/products/{product_id}/download",
        params={"device_fingerprint": DEVICE},
    )
    assert missing.status_code == 401
    assert missing.json()["code"] == "LICENSE_TOKEN_REQUIRED"

    forged = client.get(
        f"/api/market/products/{product_id}/download",
        params={"device_fingerprint": DEVICE},
        headers=_auth("not-a-real-license-token-but-long-enough"),
    )
    assert forged.status_code == 401


# ---------------------------------------------------------------------------
# 结算对账 / 申诉闭环 / 后台概览（资损与法律救济两条线）
# ---------------------------------------------------------------------------
def test_settlement_matches_ledger_and_exports_csv(client, author):
    """分账必须精确：9900 分、share_bps=7000 → 作者 6930 / 平台 2970，一分不差。"""
    _, token = author
    _purchase_and_activate(client, token)

    data = client.get("/api/market/admin/settlement", headers={"Authorization": ADMIN})
    assert data.status_code == 200, data.text
    assert data.json()["totals"] == {
        "orders": 1,
        "gross_cents": 9900,
        "platform_fee_cents": 2970,
        "author_share_cents": 6930,
    }

    csv_response = client.get(
        "/api/market/admin/settlement", params={"format": "csv"}, headers={"Authorization": ADMIN}
    )
    assert csv_response.status_code == 200
    assert "text/csv" in csv_response.headers["content-type"]
    text = csv_response.text
    assert text.startswith("order_no,created_at,status")
    assert "9900" in text and "2970" in text and "6930" in text
    assert '"TOTAL"' in text


def test_rejected_product_can_appeal_and_be_restored_to_review(client, author):
    """驳回 → 申诉 → 接受 → 回到待审。这是上传者唯一的救济路径，不能断。"""
    _, token = author
    product_id = _create_product(client, token)
    _upload_version(client, token, product_id)
    assert _file_material(client, token, product_id, "ip_proof", "proof.pdf").status_code == 201
    assert _file_material(client, token, product_id, "test_report", "report.pdf").status_code == 201
    _sign_all_agreements(client, token)
    assert client.post(f"/api/market/products/{product_id}/submit", headers=_auth(token)).status_code == 200

    rejected = client.post(
        f"/api/market/admin/products/{product_id}/review",
        headers={"Authorization": ADMIN},
        json={"decision": "reject", "reason_code": "MATERIAL_MISSING", "note": "自测报告缺少覆盖范围说明"},
    )
    assert rejected.status_code == 200, rejected.text
    assert rejected.json()["status"] == "rejected"

    appeal = client.post(
        f"/api/market/products/{product_id}/appeals",
        headers=_auth(token),
        json={"statement": "自测报告已补充完整覆盖范围与边界用例说明，请复核该材料的有效性。"},
    )
    assert appeal.status_code == 201, appeal.text

    queue = client.get("/api/market/admin/appeals", headers={"Authorization": ADMIN})
    assert queue.status_code == 200
    appeal_id = next(
        item["id"] for item in queue.json()["items"] if item["product_id"] == product_id
    )

    decided = client.post(
        f"/api/market/admin/appeals/{appeal_id}/decide",
        headers={"Authorization": ADMIN},
        json={"decision": "accept", "note": "材料已补齐，恢复审核"},
    )
    assert decided.status_code == 200, decided.text
    assert decided.json()["product_status"] == "pending_review"


def test_draft_cannot_be_appealed(client, author):
    _, token = author
    product_id = _create_product(client, token)
    draft = client.post(
        f"/api/market/products/{product_id}/appeals",
        headers=_auth(token),
        json={"statement": "草稿状态不应该允许申诉，这句话已经超过二十个字了。"},
    )
    assert draft.status_code == 409
    assert draft.json()["code"] == "APPEAL_STATUS_INVALID"


def test_admin_summary_and_order_list_reflect_purchase(client, author):
    _, token = author
    _, _, paid, _ = _purchase_and_activate(client, token)

    summary = client.get("/api/market/admin/summary", headers={"Authorization": ADMIN})
    assert summary.status_code == 200, summary.text
    body = summary.json()
    assert body["published"] == 1
    assert body["orders"] == 1
    assert body["paid_orders"] == 1
    assert body["active_licenses"] == 1
    assert body["net_gross_cents"] == 9900
    assert body["distribution_enabled"] is False

    orders = client.get("/api/market/admin/orders", headers={"Authorization": ADMIN})
    assert orders.status_code == 200
    assert [item["order_no"] for item in orders.json()["items"]] == [paid["order"]["order_no"]]


# ---------------------------------------------------------------------------
# 作者侧列表 / 公开可见性 / 审核队列 / 下架 / 更新策略 / 模型目录 / 中转
# ---------------------------------------------------------------------------
def test_author_sees_only_own_products(client, author):
    _, token = author
    mine_id = _create_product(client, token)

    second = client.post(
        "/api/market/authors",
        json={
            "kind": "individual",
            "display_name": "另一位作者",
            "legal_name": "李四",
            "contact_email": "other@example.invalid",
            "payout_ref": "alipay:lisi",
        },
    ).json()
    other_id = _create_product(client, second["author_token"])

    mine = client.get("/api/market/products/mine", headers=_auth(token))
    assert mine.status_code == 200
    ids = {item["id"] for item in mine.json()["items"]}
    assert mine_id in ids
    assert other_id not in ids


def test_public_detail_hides_unpublished_product(client, author):
    _, token = author
    draft_id = _create_product(client, token)
    hidden = client.get(f"/api/market/products/{draft_id}")
    assert hidden.status_code == 404
    assert hidden.json()["code"] == "PRODUCT_NOT_FOUND"


def test_review_queue_exposes_materials_and_reason_codes(client, author):
    _, token = author
    product_id = _create_product(client, token)
    _upload_version(client, token, product_id)
    assert _file_material(client, token, product_id, "ip_proof", "proof.pdf").status_code == 201
    assert _file_material(client, token, product_id, "test_report", "report.pdf").status_code == 201
    _sign_all_agreements(client, token)
    assert client.post(f"/api/market/products/{product_id}/submit", headers=_auth(token)).status_code == 200

    queue = client.get("/api/market/admin/queue", headers={"Authorization": ADMIN})
    assert queue.status_code == 200, queue.text
    body = queue.json()
    entry = next(item for item in body["items"] if item["product"]["id"] == product_id)
    assert {material["kind"] for material in entry["materials"]} == {"ip_proof", "test_report"}
    assert set(entry["required_materials"]) == {"ip_proof", "test_report"}
    # 驳回原因码必须由后端下发，前端不许硬编码
    codes = {item["code"] for item in body["reason_codes"]}
    assert {"CONTENT_POLICY", "IP_RISK", "MATERIAL_MISSING", "SECURITY_RISK"} <= codes


def test_admin_products_filters_by_status(client, author):
    _, token = author
    product_id = _create_product(client, token)

    drafts = client.get(
        "/api/market/admin/products", params={"status": "draft"}, headers={"Authorization": ADMIN}
    )
    assert drafts.status_code == 200
    assert product_id in {item["product"]["id"] for item in drafts.json()["items"]}

    published = client.get(
        "/api/market/admin/products", params={"status": "published"}, headers={"Authorization": ADMIN}
    )
    assert product_id not in {item["product"]["id"] for item in published.json()["items"]}


def test_delist_requires_reason_and_blocks_further_orders(client, author):
    _, token = author
    product_id, tier_id, _, _ = _purchase_and_activate(client, token)

    too_short = client.post(
        f"/api/market/admin/products/{product_id}/delist",
        headers={"Authorization": ADMIN},
        json={"reason": "下架"},
    )
    assert too_short.status_code == 422

    delisted = client.post(
        f"/api/market/admin/products/{product_id}/delist",
        headers={"Authorization": ADMIN},
        json={"reason": "上传者申请下架，等待修复安全披露"},
    )
    assert delisted.status_code == 200, delisted.text
    assert delisted.json()["status"] == "delisted"

    blocked = client.post(
        "/api/market/orders",
        json={"product_id": product_id, "tier_id": tier_id, "buyer_email": "late@example.invalid"},
    )
    assert blocked.status_code == 409
    assert blocked.json()["code"] == "PRODUCT_NOT_PUBLISHED"


def test_update_policy_hard_floor_blocks_old_client(client, author):
    _, token = author
    _, _, _, activation = _purchase_and_activate(client, token)
    sync_token = activation["desktop_sync_token"]

    policy = client.get("/api/market/admin/update-policy", headers={"Authorization": ADMIN})
    assert policy.status_code == 200
    assert policy.json()["hard_floor"] == "0.9.0"

    blocked = client.get(
        "/api/market/desktop/sync",
        params={"client_version": "0.5.0"},
        headers=_auth(sync_token),
    )
    assert blocked.status_code == 200
    assert blocked.json()["update"]["blocking"] is True
    assert blocked.json()["update"]["reason"] == "HARD_FLOOR"

    lowered = client.put(
        "/api/market/admin/update-policy",
        headers={"Authorization": ADMIN},
        json={"min_client": "0.4.0", "hard_floor": "0.3.0", "deadline": None, "policy_note": "放宽下限"},
    )
    assert lowered.status_code == 200, lowered.text

    allowed = client.get(
        "/api/market/desktop/sync",
        params={"client_version": "0.5.0"},
        headers=_auth(sync_token),
    )
    assert allowed.json()["update"]["blocking"] is False


def test_admin_models_lists_seeded_catalog(client):
    models = client.get("/api/market/admin/models", headers={"Authorization": ADMIN})
    assert models.status_code == 200
    items = models.json()["items"]
    by_id = {item["id"]: item for item in items}
    assert {"gpt-5.1", "claude-opus-4.5", "deepseek-v4", "qwen3.5-max", "kimi-k2.5", "glm-5"} <= set(by_id)
    assert by_id["deepseek-v4"]["region"] == "cn"
    assert by_id["gpt-5.1"]["region"] == "global"


def test_relay_is_switch_only_and_never_wires_upstream(client):
    """中转站只提供接口与开关，上游归属平台所有者 —— 这条语义必须钉死。"""
    status = client.get("/api/market/relay/status")
    assert status.status_code == 200
    body = status.json()
    assert body["relay_enabled"] is False
    assert body["enabled_channels"] == 0
    assert body["wired"] is False
    assert "平台所有者" in body["ownership_note"]

    off = client.post("/api/market/relay/proxy")
    assert off.status_code == 409
    assert off.json()["code"] == "RELAY_DISABLED"

    enabled = client.put(
        "/api/market/admin/relay/settings",
        headers={"Authorization": ADMIN},
        json={"relay_enabled": True, "require_license": False},
    )
    assert enabled.status_code == 200, enabled.text

    no_channel = client.post("/api/market/relay/proxy")
    assert no_channel.status_code == 503
    assert no_channel.json()["code"] == "RELAY_CHANNEL_UNAVAILABLE"

    created = client.post(
        "/api/market/admin/relay/channels",
        headers={"Authorization": ADMIN},
        json={"label": "华东主渠道", "region": "cn", "upstream_ref": "owner-provided", "enabled": True},
    )
    assert created.status_code == 201, created.text
    channel_id = created.json()["id"]

    updated = client.put(
        f"/api/market/admin/relay/channels/{channel_id}",
        headers={"Authorization": ADMIN},
        json={"label": "华东主渠道（改）", "region": "cn", "enabled": True, "note": "平台所有者提供"},
    )
    assert updated.status_code == 200, updated.text
    assert updated.json()["label"] == "华东主渠道（改）"

    not_wired = client.post("/api/market/relay/proxy")
    assert not_wired.status_code == 501
    assert not_wired.json()["code"] == "RELAY_UPSTREAM_NOT_WIRED"

    admin_view = client.get("/api/market/admin/relay", headers={"Authorization": ADMIN})
    assert admin_view.status_code == 200
    assert admin_view.json()["settings"]["relay_enabled"] is True
    assert len(admin_view.json()["channels"]) == 1



