#!/usr/bin/env python3
"""买家购买态六态真实 HTTP 实测。

真起 uvicorn（127.0.0.1 随机端口），用 httpx 走真实 socket 请求；数据库、上传目录、
签名密钥全部落在临时目录，不触碰生产数据，不接真实支付与真实分发。

覆盖六态：
    未购 / 已购未激活 / 已激活 / 退款中 / 已吊销 / 有新版本可用

同时对比「同一商品、同一路径、带不带买家令牌」的字段集合差异。

用法：
    server\\.venv\\Scripts\\python.exe server/scripts/marketplace_purchase_states.py
"""
from __future__ import annotations

import base64
from datetime import datetime, timezone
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
# 本脚本的等待预算：连接超时与线程回收窗口，属脚本参数。
HTTP_TIMEOUT_SECONDS = 30
READY_POLL_SECONDS = 0.1
THREAD_JOIN_SECONDS = 10


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def configure_environment(base: Path, admin_token: str) -> None:
    from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
    from cryptography.hazmat.primitives.serialization import Encoding, NoEncryption, PrivateFormat, PublicFormat

    private_key = Ed25519PrivateKey.generate()
    private_raw = private_key.private_bytes(Encoding.Raw, PrivateFormat.Raw, NoEncryption())
    public_raw = private_key.public_key().public_bytes(Encoding.Raw, PublicFormat.Raw)
    os.environ.update({
        "DATABASE_URL": f"sqlite:///{(base / 'site.db').as_posix()}",
        "UPLOAD_DIR": str(base / "uploads"),
        "MARKET_UPLOAD_DIR": str(base / "uploads" / "market"),
        "PAGE_WHITELIST_FILE": str(base / "pages.json"),
        "ADMIN_TOKEN": admin_token,
        "SESSION_SECRET": "purchase-states-session-secret",
        "PRIVACY_SALT": "purchase-states-privacy-salt",
        "COOKIE_SECURE": "false",
        "SITE_ENV_FILE": str(base / ".env"),
        "LICENSE_KEY_ID": "purchase-states-key-1",
        "LICENSE_PRIVATE_KEY": base64.urlsafe_b64encode(private_raw).decode("ascii").rstrip("="),
        "LICENSE_PUBLIC_KEY": base64.urlsafe_b64encode(public_raw).decode("ascii").rstrip("="),
    })
    (base / "pages.json").write_text('["/index.html"]', encoding="utf-8")
    for key in ("MARGUERITE_MULTITENANT_ENABLED", "SMTP_HOST", "WECHAT_MCHID"):
        os.environ.pop(key, None)


def zip_bytes(version: str) -> bytes:
    buffer = io.BytesIO()
    with zipfile.ZipFile(buffer, "w", zipfile.ZIP_DEFLATED) as archive:
        archive.writestr("skill/main.py", f"def run():\n    return 'purchase-states-{version}'\n")
        archive.writestr("manifest.json", json.dumps({"id": "longform", "version": version}))
    return buffer.getvalue()


def main() -> int:
    admin_token = "purchase-states-admin-2026"
    base = Path(tempfile.mkdtemp(prefix="marguerite-purchase-states-"))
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

    port = free_port()
    server = uvicorn.Server(uvicorn.Config(app, host="127.0.0.1", port=port, log_level="warning"))
    thread = threading.Thread(target=server.run, daemon=True)
    thread.start()

    evidence: dict = {
        "generated_at": datetime.now(timezone.utc).isoformat(timespec="seconds"),
        "base_url": f"http://127.0.0.1:{port}",
        "temp_dir": str(base),
        "states": {},
        "result": "running",
    }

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

        admin_headers = {"Authorization": f"Bearer {admin_token}"}
        agreements = client.get("/api/market/agreements").json()
        author = client.post("/api/market/authors", json={
            "kind": "individual", "display_name": "六态工作室", "legal_name": "六态测试主体",
            "contact_email": "states@example.invalid", "phone": "13800000000", "country": "CN",
            "id_type": "id_card", "id_last4": "1234", "payout_ref": "bank:states-0001",
        }).json()
        author_headers = {"Authorization": f"Bearer {author['author_token']}"}
        for item in agreements["items"]:
            signed = client.post("/api/market/authors/agreements/sign", headers=author_headers, json={
                "code": item["code"], "version": item["version"],
                "signer_name": "六态测试主体", "confirmed": True,
            })
            signed.raise_for_status()

        gateway = client.post("/api/gateway/admin/channels", headers=admin_headers, json={
            "kind": "openai_self_hosted", "name": "官方直连-六态实测", "provider": "OpenAI",
            "base_url": "https://gateway.example.invalid/v1", "credential_kind": "none",
            "models": [{
                "public_id": "gpt-5.1", "upstream_model": "gpt-5.1",
                "version": "2026-11", "display_name": "GPT-5.1 官方直连",
            }],
        })
        gateway.raise_for_status()

        def publish_product(title: str) -> tuple[dict, dict]:
            product = client.post("/api/market/products", headers=author_headers, json={
                "slot": "skill", "title": title,
                "summary": "六态购买态实测商品，数据全部来自真实接口。",
            }).json()
            tier = client.post(f"/api/market/products/{product['id']}/tiers", headers=author_headers, json={
                "code": "pro", "name": "专业版", "price_cents": 9900, "license_scope": "personal",
                "max_devices": 2, "share_bps": 7000, "offline_grace_seconds": 604800,
                "features": ["longform", "export"], "model_grants": ["gpt-5.1", "deepseek-v4"],
                "perks": [
                    {"kind": "consumable", "code": "tokens", "name": "1000 次生成",
                     "quantity": 1000, "validity_days": 365},
                    {"kind": "entitlement", "code": "priority", "name": "优先支持", "quantity": 1},
                ],
            }).json()
            version = client.post(
                f"/api/market/products/{product['id']}/versions", headers=author_headers,
                data={"metadata": json.dumps({
                    "version": "1.0.0", "changelog": "首个版本", "min_client": "1.0.0",
                })},
                files={"file": ("bundle.zip", zip_bytes("1.0.0"), "application/zip")},
            )
            version.raise_for_status()
            for kind in ("ip_proof", "test_report"):
                material = client.post(
                    f"/api/market/products/{product['id']}/materials", headers=author_headers,
                    data={"kind": kind, "note": f"{kind} 一次性备案"},
                    files={"file": ("proof.png", b"\x89PNG\r\n\x1a\nstates", "image/png")},
                )
                material.raise_for_status()
            client.post(f"/api/market/products/{product['id']}/submit", headers=author_headers).raise_for_status()
            client.post(f"/api/market/admin/products/{product['id']}/review", headers=admin_headers, json={
                "decision": "approve", "reason_code": "", "note": "材料齐全",
            }).raise_for_status()
            published = client.post(
                f"/api/market/admin/products/{product['id']}/publish", headers=admin_headers
            )
            published.raise_for_status()
            return published.json(), tier

        product, tier = publish_product("六态商品")
        other, _ = publish_product("未购对照商品")

        models = client.get("/api/market/models").json()
        evidence["model_catalog"] = {
            "http": 200,
            "gpt_5_1": next(item for item in models["items"] if item["id"] == "gpt-5.1"),
        }

        catalog = client.get("/api/market/catalog?slot=skill").json()
        catalog_item = next(item for item in catalog["items"] if item["id"] == product["id"])
        public_detail = client.get(f"/api/market/products/{product['id']}").json()
        evidence["public_projection"] = {
            "catalog_version_keys": sorted(catalog_item["version"]),
            "catalog_author_kind": catalog_item["author_kind"],
            "detail_version_keys": sorted(public_detail["versions"][0]),
            "detail_download": public_detail["download"],
        }

        order_response = client.post("/api/market/orders", json={
            "product_id": product["id"], "tier_id": tier["id"],
            "buyer_email": "buyer@example.invalid", "idempotency_key": "states-1",
        })
        order_response.raise_for_status()
        order = order_response.json()
        buyer_headers = {"Authorization": f"Bearer {order['buyer_token']}"}

        def record_state(name: str, product_id: str) -> dict:
            response = client.get(
                f"/api/market/purchases/status?product_id={product_id}", headers=buyer_headers
            )
            body = response.json()
            evidence["states"][name] = {"http": response.status_code, "body": body}
            print(f"[state] {name}: http={response.status_code} state={body.get('state')}")
            return body

        record_state("not_purchased", other["id"])

        paid = client.post(f"/api/market/orders/{order['id']}/pay", json={"provider": "sandbox"})
        paid.raise_for_status()
        inactive = record_state("purchased_inactive", product["id"])
        assert inactive["state"] == "purchased_inactive"

        without_token = client.get(f"/api/market/products/{product['id']}")
        with_token = client.get(f"/api/market/products/{product['id']}", headers=buyer_headers)
        without_body = without_token.json()
        with_body = with_token.json()
        evidence["field_diff"] = {
            "request_path": f"/api/market/products/{product['id']}",
            "without_buyer_token": {
                "http": without_token.status_code,
                "version_keys": sorted(without_body["versions"][0]),
                "download": without_body["download"],
            },
            "with_buyer_token": {
                "http": with_token.status_code,
                "version_keys": sorted(with_body["versions"][0]),
                "download": with_body["download"],
                "filename": with_body["versions"][0].get("filename"),
                "sha256_prefix": (with_body["versions"][0].get("sha256") or "")[:16],
                "scan_status": with_body["versions"][0].get("scan_status"),
            },
            "added_version_keys": sorted(
                set(with_body["versions"][0]) - set(without_body["versions"][0])
            ),
            "leaked_to_public": sorted(
                set(without_body["versions"][0]) & {"filename", "sha256", "scan_status"}
            ),
        }

        license_id = paid.json()["license"]["id"]
        activated = client.post(f"/api/market/licenses/{license_id}/activate", json={
            "buyer_email": "buyer@example.invalid", "device_fingerprint": "states-device-0001",
            "device_name": "Windows 六态实测机", "client_version": "1.2.0",
        })
        activated.raise_for_status()
        active = record_state("active", product["id"])
        assert active["state"] == "active"

        new_version = client.post(
            f"/api/market/products/{product['id']}/versions", headers=author_headers,
            data={"metadata": json.dumps({
                "version": "1.1.0", "changelog": "新增导出模板", "min_client": "1.0.0",
            })},
            files={"file": ("bundle.zip", zip_bytes("1.1.0"), "application/zip")},
        )
        new_version.raise_for_status()
        update = record_state("update_available", product["id"])
        assert update["state"] == "update_available"

        refund_request = client.post(
            f"/api/market/purchases/{order['id']}/refund-request",
            headers=buyer_headers, json={"reason": "功能不符合预期"},
        )
        refund_request.raise_for_status()
        pending = record_state("refund_pending", product["id"])
        assert pending["state"] == "refund_pending"

        refunded = client.post(
            f"/api/market/admin/orders/{order['id']}/refund",
            headers=admin_headers, json={"reason": "同意退款"},
        )
        refunded.raise_for_status()
        revoked = record_state("revoked", product["id"])
        assert revoked["state"] == "revoked"

        purchases = client.get("/api/market/purchases", headers=buyer_headers)
        evidence["purchases_list"] = {
            "http": purchases.status_code,
            "states": [item["state"] for item in purchases.json()["items"]],
        }
        client.close()
    finally:
        server.should_exit = True
        thread.join(timeout=THREAD_JOIN_SECONDS)

    evidence["result"] = "pass"
    output = REPO_ROOT / "artifacts" / "marketplace-purchase-states-2026-11-14.json"
    output.parent.mkdir(parents=True, exist_ok=True)
    output.write_text(json.dumps(evidence, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"\nEVIDENCE {output}")
    print("RESULT pass")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
