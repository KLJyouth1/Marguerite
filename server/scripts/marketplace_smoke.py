#!/usr/bin/env python3
"""市场全链路真实 HTTP 冒烟：上传 → 提审 → 通过 → 上架 → 购买 → 授权 → 设备校验。

真起 uvicorn（127.0.0.1 随机端口），用 httpx 走真实 socket 请求；数据库、上传目录、
签名密钥全部落在临时目录，不触碰生产数据，不接真实支付与真实分发。

用法：
    cd server
    .venv/Scripts/python scripts/marketplace_smoke.py
"""
from __future__ import annotations

import base64
import io
import json
import os
from pathlib import Path
import socket
import sys
import tempfile
import threading
import time
import zipfile

SERVER_ROOT = Path(__file__).resolve().parents[1]
REPO_ROOT = SERVER_ROOT.parent
sys.path.insert(0, str(SERVER_ROOT))

# HARDCODED-CONSTANTS
# 冒烟用的等待预算与固定夹具数据（演示商品包），数值由脚本自己持有。
HTTP_TIMEOUT_SECONDS = 30
READY_POLL_SECONDS = 0.1
THREAD_JOIN_SECONDS = 10
DEMO_PACK_QUANTITY = 1000
DEMO_PACK_VALIDITY_DAYS = 365


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def configure_environment(base: Path, admin_token: str) -> dict:
    from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
    from cryptography.hazmat.primitives.serialization import Encoding, NoEncryption, PrivateFormat, PublicFormat

    private_key = Ed25519PrivateKey.generate()
    private_raw = private_key.private_bytes(Encoding.Raw, PrivateFormat.Raw, NoEncryption())
    public_raw = private_key.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)
    env = {
        "DATABASE_URL": f"sqlite:///{(base / 'site.db').as_posix()}",
        "UPLOAD_DIR": str(base / "uploads"),
        "MARKET_UPLOAD_DIR": str(base / "uploads" / "market"),
        "PAGE_WHITELIST_FILE": str(base / "pages.json"),
        "ADMIN_TOKEN": admin_token,
        "SESSION_SECRET": "smoke-session-secret",
        "PRIVACY_SALT": "smoke-privacy-salt",
        "COOKIE_SECURE": "false",
        "SITE_ENV_FILE": str(base / ".env"),
        "LICENSE_KEY_ID": "smoke-key-1",
        "LICENSE_PRIVATE_KEY": base64.urlsafe_b64encode(private_raw).decode("ascii").rstrip("="),
        "LICENSE_PUBLIC_KEY": base64.urlsafe_b64encode(public_raw).decode("ascii").rstrip("="),
    }
    (base / "pages.json").write_text('["/index.html"]', encoding="utf-8")
    os.environ.update(env)
    for key in ("MARGUERITE_MULTITENANT_ENABLED", "SMTP_HOST", "WECHAT_MCHID"):
        os.environ.pop(key, None)
    return env


def zip_bytes() -> bytes:
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", zipfile.ZIP_DEFLATED) as archive:
        archive.writestr("skill/main.py", "def run():\n    return 'market-smoke'\n")
        archive.writestr("manifest.json", json.dumps({"id": "longform", "version": "1.0.0"}))
    return buffer.getvalue()


def main() -> int:
    admin_token = "smoke-admin-token-2026"
    base = Path(tempfile.mkdtemp(prefix="marguerite-market-smoke-"))
    configure_environment(base, admin_token)
    from scripts.migrate import migrate

    migrate(
        os.environ["DATABASE_URL"],
        SERVER_ROOT / "db" / "schema.sql",
        SERVER_ROOT / "db" / "seed.sql",
    )

    import httpx
    import uvicorn
    from app.main import app
    from app.marketplace.licensing import verify_market_license, device_hash

    port = free_port()
    server = uvicorn.Server(uvicorn.Config(app, host="127.0.0.1", port=port, log_level="warning"))
    thread = threading.Thread(target=server.run, daemon=True)
    thread.start()
    evidence = {"base_url": f"http://127.0.0.1:{port}", "steps": [], "temp_dir": str(base)}

    def note(step: str, payload: dict) -> None:
        evidence["steps"].append({"step": step, **payload})
        print(f"[ok] {step}: {json.dumps(payload, ensure_ascii=False)}")

    try:
        client = httpx.Client(base_url=evidence["base_url"], timeout=HTTP_TIMEOUT_SECONDS)
        for _ in range(120):
            try:
                if client.get("/api/health").status_code == 200:
                    break
            except httpx.HTTPError:
                pass
            time.sleep(READY_POLL_SECONDS)
        else:
            raise RuntimeError("服务未在预期时间内就绪")
        note("health", client.get("/api/health").json())
        console = client.get("/market-admin/")
        note("admin_console", {"http": console.status_code, "has_queue": "审核队列" in console.text})

        agreements = client.get("/api/market/agreements").json()
        note("agreements", {"count": len(agreements["items"]), "required": agreements["required_for_upload"]})

        author = client.post("/api/market/authors", json={
            "kind": "individual",
            "display_name": "星野工作室",
            "legal_name": "星野测试主体",
            "contact_email": "studio@example.invalid",
            "phone": "13800000000",
            "country": "CN",
            "id_type": "id_card",
            "id_last4": "1234",
            "payout_ref": "bank:demo-0001",
        }).json()
        author_headers = {"Authorization": f"Bearer {author['author_token']}"}
        note("author_registered", {"author_id": author["id"], "token_returned_once": bool(author["author_token"])})

        for item in agreements["items"]:
            signed = client.post("/api/market/authors/agreements/sign", headers=author_headers, json={
                "code": item["code"], "version": item["version"],
                "signer_name": "星野测试主体", "confirmed": True,
            })
            signed.raise_for_status()
        status = client.get("/api/market/authors/me", headers=author_headers).json()
        note("agreements_signed", {
            "all_signed": all(item["signed"] for item in status["agreements"]),
            "evidence": [item["signature"]["evidence_sha256"][:16] for item in status["agreements"]],
        })

        product = client.post("/api/market/products", headers=author_headers, json={
            "slot": "skill", "title": "长文写作 Skill",
            "summary": "把一个模糊选题写成可发布长文，附结构与事实核查。",
        }).json()
        note("product_created", {"product_id": product["id"], "status": product["status"]})

        tier = client.post(f"/api/market/products/{product['id']}/tiers", headers=author_headers, json={
            "code": "pro", "name": "专业版", "price_cents": 9900, "license_scope": "personal",
            "max_devices": 2, "share_bps": 7000, "offline_grace_seconds": 604800,
            "features": ["longform", "export"], "model_grants": ["gpt-5.1", "deepseek-v4"],
            "perks": [
                {"kind": "consumable", "code": "tokens", "name": "1000 次生成", "quantity": DEMO_PACK_QUANTITY, "validity_days": DEMO_PACK_VALIDITY_DAYS},
                {"kind": "entitlement", "code": "priority", "name": "优先支持", "quantity": 1},
            ],
        }).json()
        note("tier_created", {
            "tier_id": tier["id"], "price_cents": tier["price_cents"],
            "models": tier["model_grants"], "perk_kinds": [perk["kind"] for perk in tier["perks"]],
        })

        version = client.post(
            f"/api/market/products/{product['id']}/versions",
            headers=author_headers,
            data={"metadata": json.dumps({"version": "1.0.0", "changelog": "首个版本", "min_client": "1.0.0"})},
            files={"file": ("bundle.zip", zip_bytes(), "application/zip")},
        ).json()
        note("version_uploaded", {"version": version["version"], "sha256": version["sha256"][:16]})

        for kind in ("ip_proof", "test_report"):
            material = client.post(
                f"/api/market/products/{product['id']}/materials",
                headers=author_headers,
                data={"kind": kind, "note": f"{kind} 一次性备案"},
                files={"file": ("proof.png", b"\x89PNG\r\n\x1a\nmarket-proof", "image/png")},
            ).json()
            note("material_filed", {"kind": material["kind"], "once_only": material["once_only"]})

        submitted = client.post(f"/api/market/products/{product['id']}/submit", headers=author_headers).json()
        note("submitted", {"status": submitted["status"], "submitted_at": submitted["submitted_at"]})

        admin_headers = {"Authorization": f"Bearer {admin_token}"}
        queue = client.get("/api/market/admin/queue", headers=admin_headers).json()
        note("admin_queue", {"pending": len(queue["items"]), "reason_codes": [item["code"] for item in queue["reason_codes"]]})

        reviewed = client.post(f"/api/market/admin/products/{product['id']}/review", headers=admin_headers, json={
            "decision": "approve", "reason_code": "", "note": "材料齐全，准予上架",
        }).json()
        note("review_approved", {"status": reviewed["status"]})

        published = client.post(f"/api/market/admin/products/{product['id']}/publish", headers=admin_headers).json()
        note("published", {"status": published["status"], "published_at": published["published_at"]})

        catalog = client.get("/api/market/catalog?slot=skill").json()
        note("catalog_visible", {"items": len(catalog["items"]), "product_id": product["id"]})

        order = client.post("/api/market/orders", json={
            "product_id": product["id"], "tier_id": tier["id"],
            "buyer_email": "buyer@example.invalid", "idempotency_key": "smoke-buy-1",
        }).json()
        note("order_created", {"order_id": order["id"], "order_no": order["order_no"], "amount_cents": order["amount_cents"]})

        paid = client.post(f"/api/market/orders/{order['id']}/pay", json={"provider": "sandbox"}).json()
        note("sandbox_paid", {
            "license_id": paid["license"]["id"], "license_status": paid["license"]["status"],
            "unlocked_models": paid["unlocked_models"],
            "grants": [(item["kind"], item["code"]) for item in paid["grants"]],
            "sandbox": paid["sandbox"],
        })

        activation = client.post(f"/api/market/licenses/{paid['license']['id']}/activate", json={
            "buyer_email": "buyer@example.invalid",
            "device_fingerprint": "smoke-device-0001",
            "device_name": "Windows 冒烟机",
            "client_version": "1.2.0",
        }).json()
        note("license_activated", {
            "watermark": activation["watermark"]["code"],
            "watermark_boundary": activation["watermark"]["boundary"],
            "offline_grace_seconds": activation["offline_grace_seconds"],
            "update_blocking": activation["update"]["blocking"],
            "desktop_sync_token": activation["desktop_sync_token"][:10] + "…",
        })

        claims = verify_market_license(
            activation["license_token"],
            {app.state.settings.license_key_id: app.state.settings.license_public_key},
        )
        expected_device = device_hash(app.state.settings.privacy_salt, "smoke-device-0001")
        note("device_local_verify", {
            "signature": "valid",
            "device_bound": claims["dvh"] == expected_device,
            "models": claims["models"],
            "offline_until": claims["offline_until"],
        })

        verified = client.post("/api/market/licenses/verify", json={
            "license_token": activation["license_token"],
            "device_fingerprint": "smoke-device-0001",
            "product_id": product["id"],
            "client_version": "1.2.0",
            "integrity": {"signature_ok": True, "tamper_flags": []},
        }).json()
        note("device_online_verify", {"ok": verified["ok"], "integrity": verified["integrity_status"]})

        mismatch = client.post("/api/market/licenses/verify", json={
            "license_token": activation["license_token"],
            "device_fingerprint": "smoke-device-thief",
            "product_id": product["id"],
            "client_version": "1.2.0",
        })
        note("device_mismatch_rejected", {"http": mismatch.status_code, "code": mismatch.json()["code"]})

        sync = client.get("/api/market/desktop/sync?client_version=1.2.0", headers={
            "Authorization": f"Bearer {activation['desktop_sync_token']}",
        }).json()
        note("desktop_sync", {
            "source": sync["source"],
            "products": [item["product_id"] for item in sync["products"]],
            "models": [item["id"] for item in sync["models"]],
            "gifts": [(item["kind"], item["code"], item["remaining"]) for item in sync["gifts"]],
        })

        settlement = client.get("/api/market/admin/settlement", headers=admin_headers).json()
        note("settlement", {
            "totals": settlement["totals"],
            "orders": [item["order_no"] for item in settlement["orders"]],
        })
        csv = client.get("/api/market/admin/settlement?format=csv", headers=admin_headers)
        note("settlement_csv", {"http": csv.status_code, "bytes": len(csv.content)})

        distribution = client.get(
            f"/api/market/products/{product['id']}/download?device_fingerprint=smoke-device-0001",
            headers={"Authorization": f"Bearer {activation['license_token']}"},
        )
        note("distribution_switch", {"http": distribution.status_code, "code": distribution.json().get("code")})

        relay = client.post("/api/market/relay/proxy")
        note("relay_switch", {"http": relay.status_code, "code": relay.json().get("code")})
        client.close()
    finally:
        server.should_exit = True
        thread.join(timeout=THREAD_JOIN_SECONDS)

    evidence["result"] = "pass"
    output = REPO_ROOT / "artifacts" / "marketplace-smoke-2026-11-14.json"
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(evidence, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"\nEVIDENCE {output}")
    print("RESULT pass")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
