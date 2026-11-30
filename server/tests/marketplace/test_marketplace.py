from __future__ import annotations

import io
import json
from pathlib import Path
import zipfile

import pytest
from fastapi.testclient import TestClient


def zip_bytes(name: str = "payload.txt", content: str = "marguerite-market-demo") -> bytes:
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", zipfile.ZIP_DEFLATED) as archive:
        archive.writestr(name, content)
        archive.writestr("manifest.json", json.dumps({"name": name}, ensure_ascii=False))
    return buffer.getvalue()


def register_author(client: TestClient, email: str = "studio@example.invalid") -> tuple[dict, dict[str, str]]:
    response = client.post("/api/market/authors", json={
        "kind": "individual",
        "display_name": "星野工作室",
        "legal_name": "星野测试主体",
        "contact_email": email,
        "phone": "13800000000",
        "country": "CN",
        "id_type": "id_card",
        "id_last4": "1234",
        "payout_ref": "bank:test-0001",
    })
    assert response.status_code == 201, response.text
    body = response.json()
    return body, {"Authorization": f"Bearer {body['author_token']}"}


def sign_all_agreements(client: TestClient, headers: dict[str, str]) -> None:
    agreements = client.get("/api/market/agreements").json()
    assert len(agreements["items"]) == 5
    for item in agreements["items"]:
        signed = client.post("/api/market/authors/agreements/sign", headers=headers, json={
            "code": item["code"], "version": item["version"],
            "signer_name": "星野测试主体", "confirmed": True,
        })
        assert signed.status_code == 200, signed.text


def create_product(client: TestClient, headers: dict[str, str], slot: str = "skill", title: str = "长文写作 Skill") -> dict:
    response = client.post("/api/market/products", headers=headers, json={
        "slot": slot, "title": title, "summary": "把一个模糊选题写成可发布长文。",
    })
    assert response.status_code == 201, response.text
    return response.json()


def upload_bundle(client: TestClient, headers: dict[str, str], product_id: str, version: str = "1.0.0") -> dict:
    response = client.post(
        f"/api/market/products/{product_id}/versions",
        headers=headers,
        data={"metadata": json.dumps({"version": version, "changelog": "首个版本", "min_client": "1.0.0"})},
        files={"file": ("bundle.zip", zip_bytes(), "application/zip")},
    )
    assert response.status_code == 201, response.text
    return response.json()


def upload_material(client: TestClient, headers: dict[str, str], product_id: str, kind: str) -> dict:
    response = client.post(
        f"/api/market/products/{product_id}/materials",
        headers=headers,
        data={"kind": kind, "note": f"{kind} 一次性备案"},
        files={"file": ("proof.png", b"\x89PNG\r\n\x1a\nmarket", "image/png")},
    )
    assert response.status_code == 201, response.text
    return response.json()


def prepare_submitted_product(client: TestClient, headers: dict[str, str], slot: str = "skill") -> dict:
    product = create_product(client, headers, slot=slot)
    upload_bundle(client, headers, product["id"])
    for kind in (("authorization_letter", "test_report") if slot == "desktop_build" else ("ip_proof", "test_report")):
        upload_material(client, headers, product["id"], kind)
    submitted = client.post(f"/api/market/products/{product['id']}/submit", headers=headers)
    assert submitted.status_code == 200, submitted.text
    assert submitted.json()["status"] == "pending_review"
    return submitted.json()


def approve_and_publish(client: TestClient, admin_headers: dict[str, str], product_id: str) -> dict:
    reviewed = client.post(f"/api/market/admin/products/{product_id}/review", headers=admin_headers, json={
        "decision": "approve", "reason_code": "", "note": "材料齐全",
    })
    assert reviewed.status_code == 200, reviewed.text
    assert reviewed.json()["status"] == "approved"
    published = client.post(f"/api/market/admin/products/{product_id}/publish", headers=admin_headers)
    assert published.status_code == 200, published.text
    assert published.json()["status"] == "published"
    return published.json()


def create_tier(client: TestClient, headers: dict[str, str], product_id: str) -> dict:
    response = client.post(f"/api/market/products/{product_id}/tiers", headers=headers, json={
        "code": "pro", "name": "专业版", "price_cents": 9900, "license_scope": "personal",
        "max_devices": 2, "share_bps": 7000, "offline_grace_seconds": 604800,
        "features": ["longform", "export"],
        "model_grants": ["gpt-5.1", "deepseek-v4"],
        "perks": [
            {"kind": "consumable", "code": "tokens", "name": "1000 次生成", "quantity": 1000, "validity_days": 365},
            {"kind": "entitlement", "code": "priority", "name": "优先支持", "quantity": 1, "validity_days": 0},
        ],
    })
    assert response.status_code == 201, response.text
    return response.json()


def buy_and_activate(client: TestClient, product_id: str, tier_id: str, device: str = "device-fingerprint-001") -> dict:
    order = client.post("/api/market/orders", json={
        "product_id": product_id, "tier_id": tier_id,
        "buyer_email": "buyer@example.invalid", "idempotency_key": "buy-1",
    })
    assert order.status_code == 201, order.text
    # 支付与激活现在都要可信身份：下单返回的 buyer_token 走 Bearer。
    buyer_headers = {"Authorization": f"Bearer {order.json()['buyer_token']}"}
    paid = client.post(
        f"/api/market/orders/{order.json()['id']}/pay", json={"provider": "sandbox"},
        headers=buyer_headers,
    )
    assert paid.status_code == 200, paid.text
    license_id = paid.json()["license"]["id"]
    activated = client.post(f"/api/market/licenses/{license_id}/activate", json={
        "buyer_email": "buyer@example.invalid", "device_fingerprint": device,
        "device_name": "Windows 测试机", "client_version": "1.2.0",
    }, headers=buyer_headers)
    assert activated.status_code == 200, activated.text
    return {"order": order.json(), "paid": paid.json(), "activation": activated.json(), "license_id": license_id}


def test_full_chain_upload_review_publish_purchase_license_device(client: TestClient, auth_headers: dict[str, str]):
    author, headers = register_author(client)
    assert author["author_token"]
    assert client.get("/api/market/authors/me", headers=headers).json()["agreements"][0]["signed"] is False

    sign_all_agreements(client, headers)
    status = client.get("/api/market/authors/me", headers=headers).json()
    assert all(item["signed"] for item in status["agreements"])

    product = prepare_submitted_product(client, headers)
    tier = create_tier(client, headers, product["id"])
    published = approve_and_publish(client, auth_headers, product["id"])
    assert published["id"] == product["id"]

    catalog = client.get("/api/market/catalog?slot=skill")
    assert catalog.status_code == 200
    assert any(item["id"] == product["id"] for item in catalog.json()["items"])

    bought = buy_and_activate(client, product["id"], tier["id"])
    paid = bought["paid"]
    assert paid["sandbox"] is True
    assert paid["license"]["status"] == "active"
    assert paid["unlocked_models"] == ["gpt-5.1", "deepseek-v4"]
    assert {item["kind"] for item in paid["grants"]} == {"consumable", "entitlement"}

    activation = bought["activation"]
    assert activation["watermark"]["code"]
    assert activation["update"]["blocking"] is False
    assert activation["desktop_sync_token"]

    settings = client.app.state.settings
    from app.marketplace.licensing import verify_market_license, device_hash
    claims = verify_market_license(
        activation["license_token"],
        {settings.license_key_id: settings.license_public_key},
    )
    assert claims["pid"] == product["id"]
    assert claims["models"] == ["gpt-5.1", "deepseek-v4"]
    assert claims["dvh"] == device_hash(settings.privacy_salt, "device-fingerprint-001")

    verified = client.post("/api/market/licenses/verify", json={
        "license_token": activation["license_token"],
        "device_fingerprint": "device-fingerprint-001",
        "product_id": product["id"],
        "client_version": "1.2.0",
        "integrity": {"signature_ok": True, "tamper_flags": []},
    })
    assert verified.status_code == 200, verified.text
    assert verified.json()["ok"] is True
    assert verified.json()["integrity_status"] == "clean"

    sync = client.get("/api/market/desktop/sync?client_version=1.2.0", headers={
        "Authorization": f"Bearer {activation['desktop_sync_token']}",
    })
    assert sync.status_code == 200, sync.text
    body = sync.json()
    assert body["source"] == "server-derived"
    assert [item["id"] for item in body["models"]] == ["deepseek-v4", "gpt-5.1"]
    assert body["products"][0]["product_id"] == product["id"]
    assert {item["kind"] for item in body["gifts"]} == {"consumable", "entitlement"}

    settlements = client.get("/api/market/admin/settlement", headers=auth_headers).json()
    assert settlements["totals"]["orders"] == 1
    assert settlements["totals"]["gross_cents"] == 9900
    assert settlements["totals"]["platform_fee_cents"] == 2970
    assert settlements["totals"]["author_share_cents"] == 6930
    row = settlements["orders"][0]
    assert row["order_id"] == bought["order"]["id"]
    assert row["buyer_email"] == "buyer@example.invalid"
    assert row["author_id"] == author["id"]

    csv = client.get("/api/market/admin/settlement?format=csv", headers=auth_headers)
    assert csv.status_code == 200
    assert "order_no" in csv.text and row["order_no"] in csv.text


def test_submit_requires_agreements_and_materials(client: TestClient):
    _, headers = register_author(client, "unsigned@example.invalid")
    product = create_product(client, headers, title="未签协议商品")
    upload_bundle(client, headers, product["id"])
    denied = client.post(f"/api/market/products/{product['id']}/submit", headers=headers)
    assert denied.status_code == 409
    assert denied.json()["code"] == "AGREEMENTS_MISSING"


def test_materials_are_filed_once(client: TestClient):
    _, headers = register_author(client, "once@example.invalid")
    sign_all_agreements(client, headers)
    product = create_product(client, headers, title="一次性备案")
    upload_material(client, headers, product["id"], "ip_proof")
    again = client.post(
        f"/api/market/products/{product['id']}/materials",
        headers=headers,
        data={"kind": "ip_proof", "note": "重复提交"},
        files={"file": ("proof.png", b"\x89PNG\r\n\x1a\nagain", "image/png")},
    )
    assert again.status_code == 409
    assert again.json()["code"] == "MATERIAL_ALREADY_FILED"


def test_rejection_reason_visible_and_appeal_returns_to_queue(client: TestClient, auth_headers: dict[str, str]):
    _, headers = register_author(client, "appeal@example.invalid")
    sign_all_agreements(client, headers)
    product = prepare_submitted_product(client, headers)
    rejected = client.post(f"/api/market/admin/products/{product['id']}/review", headers=auth_headers, json={
        "decision": "reject", "reason_code": "MATERIAL_MISSING", "note": "权属证明缺少作者签名页",
    })
    assert rejected.status_code == 200
    assert rejected.json()["status"] == "rejected"

    visible = client.get(f"/api/market/products/{product['id']}", headers=headers).json()
    assert visible["reject_reason_code"] == "MATERIAL_MISSING"
    assert "签名页" in visible["reject_note"]
    assert visible["reject_reason"]

    appeal = client.post(f"/api/market/products/{product['id']}/appeals", headers=headers, json={
        "statement": "作者签名页在附件第二页，请复核后恢复审核流程。",
    })
    assert appeal.status_code == 201, appeal.text
    decided = client.post(f"/api/market/admin/appeals/{appeal.json()['id']}/decide", headers=auth_headers, json={
        "decision": "accept", "note": "复核通过，退回待审",
    })
    assert decided.status_code == 200
    assert decided.json()["product_status"] == "pending_review"


def test_license_is_bound_to_device_and_tamper_is_rejected(client: TestClient, auth_headers: dict[str, str]):
    _, headers = register_author(client, "device@example.invalid")
    sign_all_agreements(client, headers)
    product = prepare_submitted_product(client, headers)
    tier = create_tier(client, headers, product["id"])
    approve_and_publish(client, auth_headers, product["id"])
    bought = buy_and_activate(client, product["id"], tier["id"], device="device-owner-0001")
    buyer_headers = {"Authorization": f"Bearer {bought['order']['buyer_token']}"}

    mismatch = client.post("/api/market/licenses/verify", json={
        "license_token": bought["activation"]["license_token"],
        "device_fingerprint": "device-thief-0002",
        "product_id": product["id"],
        "client_version": "1.2.0",
    })
    assert mismatch.status_code == 403
    assert mismatch.json()["code"] == "LICENSE_DEVICE_MISMATCH"

    token = bought["activation"]["license_token"]
    header, payload, signature = token.split(".")
    tampered = f"{header}.{payload}.{signature[:-4]}AAAA"
    forged = client.post("/api/market/licenses/verify", json={
        "license_token": tampered,
        "device_fingerprint": "device-owner-0001",
        "product_id": product["id"],
        "client_version": "1.2.0",
    })
    assert forged.status_code == 401
    assert forged.json()["code"] == "TOKEN_SIGNATURE_INVALID"

    second_device = client.post(f"/api/market/licenses/{bought['license_id']}/activate", json={
        "buyer_email": "buyer@example.invalid", "device_fingerprint": "device-second-0003",
        "device_name": "第二台", "client_version": "1.2.0",
    }, headers=buyer_headers)
    assert second_device.status_code == 200

    third_device = client.post(f"/api/market/licenses/{bought['license_id']}/activate", json={
        "buyer_email": "buyer@example.invalid", "device_fingerprint": "device-third-0004",
        "device_name": "第三台", "client_version": "1.2.0",
    }, headers=buyer_headers)
    assert third_device.status_code == 409
    assert third_device.json()["code"] == "LICENSE_DEVICE_LIMIT"


def test_refund_revokes_license_and_model_unlocks(client: TestClient, auth_headers: dict[str, str]):
    _, headers = register_author(client, "refund@example.invalid")
    sign_all_agreements(client, headers)
    product = prepare_submitted_product(client, headers)
    tier = create_tier(client, headers, product["id"])
    approve_and_publish(client, auth_headers, product["id"])
    bought = buy_and_activate(client, product["id"], tier["id"])
    import sqlite3
    with sqlite3.connect(client.app.state.settings.database_url.removeprefix('sqlite:///')) as db:
        db.execute('UPDATE market_tiers SET share_bps=0 WHERE id=?', (tier['id'],))
    refund_url = f"/api/market/admin/orders/{bought['order']['id']}/refund"
    assert client.post(refund_url, headers=headers, json={'reason': 'fixture'}).status_code in (401, 403)
    refunded = client.post(refund_url, headers=auth_headers, json={
        "reason": "用户退款测试",
    })
    assert refunded.status_code == 200
    assert refunded.json()["status"] == "refunded"

    verified = client.post("/api/market/licenses/verify", json={
        "license_token": bought["activation"]["license_token"],
        "device_fingerprint": "device-fingerprint-001",
        "product_id": product["id"],
        "client_version": "1.2.0",
    })
    assert verified.status_code == 409
    assert verified.json()["code"] == "LICENSE_NOT_ACTIVE"

    sync = client.get("/api/market/desktop/sync?client_version=1.2.0", headers={
        "Authorization": f"Bearer {bought['activation']['desktop_sync_token']}",
    })
    assert sync.status_code == 401
    assert sync.json()["code"] == "DEVICE_TOKEN_INVALID"

    settlements = client.get("/api/market/admin/settlement", headers=auth_headers).json()
    assert settlements["totals"]["gross_cents"] == 0
    assert settlements["totals"]["platform_fee_cents"] == 0
    assert settlements["totals"]["author_share_cents"] == 0


def test_forced_update_floor_blocks_old_client(client: TestClient, auth_headers: dict[str, str]):
    _, headers = register_author(client, "update@example.invalid")
    sign_all_agreements(client, headers)
    product = prepare_submitted_product(client, headers)
    tier = create_tier(client, headers, product["id"])
    approve_and_publish(client, auth_headers, product["id"])
    bought = buy_and_activate(client, product["id"], tier["id"])

    saved = client.put("/api/market/admin/update-policy", headers=auth_headers, json={
        "min_client": "1.5.0", "hard_floor": "1.5.0", "deadline": None, "policy_note": "安全修复要求",
    })
    assert saved.status_code == 200, saved.text
    blocked = client.post("/api/market/licenses/verify", json={
        "license_token": bought["activation"]["license_token"],
        "device_fingerprint": "device-fingerprint-001",
        "product_id": product["id"],
        "client_version": "1.2.0",
    })
    assert blocked.status_code == 426
    assert blocked.json()["code"] == "MARKET_UPDATE_REQUIRED"


def test_relay_only_exposes_switches(client: TestClient, auth_headers: dict[str, str]):
    assert client.post("/api/market/relay/proxy").json()["code"] == "RELAY_DISABLED"
    enabled = client.put("/api/market/admin/relay/settings", headers=auth_headers, json={"relay_enabled": True})
    assert enabled.status_code == 200
    assert enabled.json()["relay_enabled"] is True
    no_channel = client.post("/api/market/relay/proxy")
    assert no_channel.status_code == 503
    assert no_channel.json()["code"] == "RELAY_CHANNEL_UNAVAILABLE"
    created = client.post("/api/market/admin/relay/channels", headers=auth_headers, json={
        "label": "官方中转-A", "region": "cn", "upstream_ref": "owner://relay-cn",
        "credential_ref": "env:RELAY_CN_KEY",
    })
    assert created.status_code == 201, created.text
    wired = client.post("/api/market/relay/proxy")
    assert wired.status_code == 501
    assert wired.json()["code"] == "RELAY_UPSTREAM_NOT_WIRED"


def test_author_cannot_see_another_authors_private_product(client: TestClient, auth_headers: dict[str, str]):
    _, headers_a = register_author(client, "author-a@example.invalid")
    _, headers_b = register_author(client, "author-b@example.invalid")
    sign_all_agreements(client, headers_a)
    product = create_product(client, headers_a, title="A 的草稿")
    hidden = client.get(f"/api/market/products/{product['id']}", headers=headers_b)
    assert hidden.status_code == 404
    assert client.get(f"/api/market/products/{product['id']}").status_code == 404
    assert client.get(f"/api/market/products/{product['id']}", headers=headers_a).status_code == 200


def test_distribution_is_disabled_by_default(client: TestClient, auth_headers: dict[str, str]):
    _, headers = register_author(client, "dist@example.invalid")
    sign_all_agreements(client, headers)
    product = prepare_submitted_product(client, headers)
    tier = create_tier(client, headers, product["id"])
    approve_and_publish(client, auth_headers, product["id"])
    bought = buy_and_activate(client, product["id"], tier["id"])
    denied = client.get(
        f"/api/market/products/{product['id']}/download?device_fingerprint=device-fingerprint-001",
        headers={"Authorization": f"Bearer {bought['activation']['license_token']}"},
    )
    assert denied.status_code == 409
    assert denied.json()["code"] == "MARKET_DISTRIBUTION_DISABLED"


def test_legacy_market_console_redirects_to_unified_admin(client: TestClient):
    login = client.post("/api/admin/login", json={"password": "test-password"})
    assert login.status_code == 200, login.text
    pending = login.json()
    verified = client.post(
        "/api/admin/login/key", json={"key": client.app.state.test_admin_key},
        headers={"X-Admin-CSRF": pending["csrf_token"]},
    )
    assert verified.status_code == 200, verified.text
    page = client.get("/market-admin/", follow_redirects=False)
    assert page.status_code == 303
    assert page.headers["location"] == "/admin/?view=eco"
    native = client.get("/admin/?view=eco")
    assert native.status_code == 200
    assert "运营总控台" in native.text


def _published_skill(client: TestClient, headers: dict[str, str], admin_headers: dict[str, str], title: str) -> tuple[dict, dict]:
    product = create_product(client, headers, slot="skill", title=title)
    upload_bundle(client, headers, product["id"])
    upload_material(client, headers, product["id"], "ip_proof")
    upload_material(client, headers, product["id"], "test_report")
    submitted = client.post(f"/api/market/products/{product['id']}/submit", headers=headers)
    assert submitted.status_code == 200, submitted.text
    tier = create_tier(client, headers, product["id"])
    approve_and_publish(client, admin_headers, product["id"])
    return product, tier


def test_catalog_public_projection_hides_download_fields(client: TestClient, auth_headers: dict[str, str]):
    _, headers = register_author(client, "public@example.invalid")
    sign_all_agreements(client, headers)
    product, _ = _published_skill(client, headers, auth_headers, "公开投影商品")

    catalog = client.get("/api/market/catalog?slot=skill").json()
    item = next(entry for entry in catalog["items"] if entry["id"] == product["id"])
    assert item["author_kind"] == "individual"
    assert set(item["version"]) == {"version", "changelog", "min_client", "size", "created_at"}

    detail = client.get(f"/api/market/products/{product['id']}").json()
    assert len(detail["versions"]) == 1
    assert set(detail["versions"][0]) == {"version", "changelog", "min_client", "size", "created_at"}
    assert detail["download"]["available"] is False
    assert detail["tiers"][0]["model_grants_detail"]


def test_purchased_buyer_can_see_download_fields(client: TestClient, auth_headers: dict[str, str]):
    _, headers = register_author(client, "buyerfields@example.invalid")
    sign_all_agreements(client, headers)
    product, tier = _published_skill(client, headers, auth_headers, "买家可见字段")
    bought = buy_and_activate(client, product["id"], tier["id"])
    buyer_headers = {"Authorization": f"Bearer {bought['order']['buyer_token']}"}

    detail = client.get(f"/api/market/products/{product['id']}", headers=buyer_headers).json()
    assert detail["download"]["available"] is True
    assert detail["versions"][0]["filename"] == "bundle.zip"
    assert detail["versions"][0]["sha256"]
    assert detail["versions"][0]["scan_status"] == "passed"


def test_first_published_at_preserved_on_republish(client: TestClient, auth_headers: dict[str, str]):
    from contextlib import closing

    from app.db import connect

    _, headers = register_author(client, "firstpublish@example.invalid")
    sign_all_agreements(client, headers)
    product, _ = _published_skill(client, headers, auth_headers, "首次上架语义")
    published = client.get(f"/api/market/products/{product['id']}", headers=headers).json()
    assert published["first_published_at"] == published["published_at"]

    with closing(connect(client.app.state.settings.database_url)) as connection:
        connection.execute(
            "UPDATE market_products SET first_published_at='2026-01-01T00:00:00+08:00', status='approved' WHERE id=?",
            (product["id"],),
        )
        connection.commit()

    again = client.post(f"/api/market/admin/products/{product['id']}/publish", headers=auth_headers)
    assert again.status_code == 200, again.text
    body = again.json()
    assert body["first_published_at"] == "2026-01-01T00:00:00+08:00"
    assert body["published_at"] != body["first_published_at"]


def test_model_display_name_comes_from_gateway_channel(client: TestClient, auth_headers: dict[str, str]):
    # 对外 public_id 必须品牌化：带上游真名会被网关拒绝（PUBLIC_IDENTITY_LEAK）。
    leaked = client.post("/api/gateway/admin/channels", headers=auth_headers, json={
        "kind": "openai_self_hosted",
        "name": "上游真名-测试",
        "provider": "OpenAI",
        "base_url": "https://gateway.example.invalid/v1",
        "credential_kind": "none",
        "models": [{
            "public_id": "gpt-5.1", "upstream_model": "gpt-5.1",
            "version": "2026-11", "display_name": "GPT-5.1 官方直连",
        }],
    })
    assert leaked.status_code == 422, leaked.text
    assert leaked.json()["code"] == "PUBLIC_IDENTITY_LEAK"

    # 品牌化 public_id + 渠道展示名：目录里以渠道展示名为准。
    created = client.post("/api/gateway/admin/channels", headers=auth_headers, json={
        "kind": "openai_self_hosted",
        "name": "官方直连-测试",
        "provider": "OpenAI",
        "base_url": "https://gateway.example.invalid/v1",
        "credential_kind": "none",
        "models": [{
            "public_id": "mg-cloud-gw", "upstream_model": "gpt-5.1",
            "version": "2026-11", "display_name": "Marguerite 云端 A",
        }],
    })
    assert created.status_code == 200, created.text

    models = client.get("/api/market/models").json()
    item = next(entry for entry in models["items"] if entry["id"] == "mg-cloud-gw")
    assert item["display_name"] == "Marguerite 云端 A"
    assert item["source"] == "gateway"


def test_purchase_states_cover_six_states(client: TestClient, auth_headers: dict[str, str]):
    _, headers = register_author(client, "sixstates@example.invalid")
    sign_all_agreements(client, headers)
    product, tier = _published_skill(client, headers, auth_headers, "六态商品")
    other, _ = _published_skill(client, headers, auth_headers, "未购对照商品")

    order = client.post("/api/market/orders", json={
        "product_id": product["id"], "tier_id": tier["id"],
        "buyer_email": "buyer@example.invalid", "idempotency_key": "six-states-1",
    })
    assert order.status_code == 201, order.text
    buyer_token = order.json()["buyer_token"]
    buyer_headers = {"Authorization": f"Bearer {buyer_token}"}

    def status_for(product_id: str) -> dict:
        response = client.get(f"/api/market/purchases/status?product_id={product_id}", headers=buyer_headers)
        assert response.status_code == 200, response.text
        return response.json()

    assert status_for(other["id"])["state"] == "not_purchased"

    paid = client.post(
        f"/api/market/orders/{order.json()['id']}/pay", json={"provider": "sandbox"},
        headers=buyer_headers,
    )
    assert paid.status_code == 200, paid.text
    inactive = status_for(product["id"])
    assert inactive["state"] == "purchased_inactive"
    assert inactive["files"]["sha256"]

    license_id = paid.json()["license"]["id"]
    activated = client.post(f"/api/market/licenses/{license_id}/activate", json={
        "buyer_email": "buyer@example.invalid", "device_fingerprint": "device-fingerprint-001",
        "device_name": "Windows 测试机", "client_version": "1.2.0",
    }, headers=buyer_headers)
    assert activated.status_code == 200, activated.text
    assert status_for(product["id"])["state"] == "active"

    upload_bundle(client, headers, product["id"], version="1.1.0")
    update = status_for(product["id"])
    assert update["state"] == "update_available"
    assert update["version"] == {"purchased": "1.0.0", "latest": "1.1.0", "update_available": True}

    requested = client.post(
        f"/api/market/purchases/{order.json()['id']}/refund-request",
        headers=buyer_headers, json={"reason": "功能不符合预期"},
    )
    assert requested.status_code == 202, requested.text
    pending = status_for(product["id"])
    assert pending["state"] == "refund_pending"
    assert pending["files"] is None

    refunded = client.post(
        f"/api/market/admin/orders/{order.json()['id']}/refund",
        headers=auth_headers, json={"reason": "同意退款"},
    )
    assert refunded.status_code == 200, refunded.text
    revoked = status_for(product["id"])
    assert revoked["state"] == "revoked"
    assert revoked["order"]["status"] == "refunded"
    assert revoked["files"] is None


def test_buyer_token_is_scoped_to_own_purchases(client: TestClient, auth_headers: dict[str, str]):
    _, headers = register_author(client, "scope@example.invalid")
    sign_all_agreements(client, headers)
    product, tier = _published_skill(client, headers, auth_headers, "买家隔离商品")

    first = client.post("/api/market/orders", json={
        "product_id": product["id"], "tier_id": tier["id"],
        "buyer_email": "buyer-one@example.invalid", "idempotency_key": "scope-1",
    }).json()
    second = client.post("/api/market/orders", json={
        "product_id": product["id"], "tier_id": tier["id"],
        "buyer_email": "buyer-two@example.invalid", "idempotency_key": "scope-2",
    }).json()
    paid = client.post(
        f"/api/market/orders/{second['id']}/pay", json={"provider": "sandbox"},
        headers={"Authorization": f"Bearer {second['buyer_token']}"},
    )
    assert paid.status_code == 200, paid.text

    first_headers = {"Authorization": f"Bearer {first['buyer_token']}"}
    denied = client.get(f"/api/market/purchases/{second['id']}", headers=first_headers)
    assert denied.status_code == 404
    assert denied.json()["code"] == "PURCHASE_NOT_FOUND"

    state = client.get(
        f"/api/market/purchases/status?product_id={product['id']}", headers=first_headers
    ).json()
    assert state["state"] == "not_purchased"

    wrong_scope = client.get("/api/market/authors/me", headers=first_headers)
    assert wrong_scope.status_code == 401
    assert wrong_scope.json()["code"] == "AUTHOR_TOKEN_INVALID"
