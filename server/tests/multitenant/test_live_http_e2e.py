from __future__ import annotations

import socket
import threading
import time

import httpx
import uvicorn

from app.main import create_app
from app.multitenant.payments import SandboxProvider


def test_live_loopback_http_full_flow_and_failure_branches(mt_client):
    del mt_client  # 只复用其隔离环境；本用例不使用 ASGI TestClient。
    with socket.socket() as probe:
        probe.bind(("127.0.0.1", 0))
        port = probe.getsockname()[1]
    config = uvicorn.Config(create_app(), host="127.0.0.1", port=port, log_level="warning", lifespan="off")
    server = uvicorn.Server(config)
    server.install_signal_handlers = lambda: None
    thread = threading.Thread(target=server.run, daemon=True)
    thread.start()
    try:
        for _ in range(100):
            if server.started:
                break
            time.sleep(0.05)
        assert server.started
        # 回环 e2e 直连本机 127.0.0.1，trust_env=False 避免宿主代理环境变量干扰路由。
        with httpx.Client(base_url=f"http://127.0.0.1:{port}", timeout=10, trust_env=False) as client:
            registered = client.post("/api/v1/auth/register", json={
                "email": "live@example.invalid", "password": "correct horse battery",
                "org_name": "Live", "device_name": "live-test",
                "agreements": [
                    {"code": item["code"], "version": item["version"]}
                    for item in client.get("/api/eco/agreements?context=register").json()["items"]
                ],
            })
            assert registered.status_code == 201, registered.text
            org_id = registered.json()["memberships"][0]["org_id"]
            csrf = registered.json()["csrf_token"]
            assert registered.json()["delivery"]["debug_url"].startswith(f"http://127.0.0.1:{port}/")
            assert client.post("/api/v1/auth/logout", headers={"X-CSRF-Token": csrf}).status_code == 200
            login = client.post("/api/v1/auth/login", json={
                "email": "live@example.invalid", "password": "correct horse battery", "device_name": "live-test",
            })
            assert login.status_code == 200, login.text
            csrf = login.json()["csrf_token"]

            order = client.post(
                f"/api/v1/orgs/{org_id}/orders", json={"plan_code": "cloud_starter", "provider": "sandbox"},
                headers={"Idempotency-Key": "live-order", "X-CSRF-Token": csrf},
            )
            assert order.status_code == 201, order.text
            order_json = order.json()
            assert order_json["notify_url"] == f"http://127.0.0.1:{port}/api/v1/payments/sandbox/callback"
            headers, body = SandboxProvider("test-sandbox-secret").callback(order_json, "live-paid", "paid")
            paid = client.post("/api/v1/payments/sandbox/callback", content=body, headers=headers)
            assert paid.status_code == 200, paid.text
            assert paid.json()["order"]["status"] == "paid"
            assert client.get(f"/api/v1/orgs/{org_id}/entitlements").json()[0]["status"] == "active"
            balance = client.get(f"/api/v1/orgs/{org_id}/quota/balances?unit=token")
            assert balance.status_code == 200, balance.text
            # 注册试用 300_000 + cloud_starter 3_000_000 同账期叠加（bec1cb7f）。
            assert balance.json()["granted"] == 3_300_000

            duplicate = client.post("/api/v1/payments/sandbox/callback", content=body, headers=headers)
            assert duplicate.status_code == 200
            assert duplicate.json()["duplicate"] is True
            ents = client.get(f"/api/v1/orgs/{org_id}/entitlements").json()
            # 试用权益 + 本单权益各一条；重复回调绝不第二次发放本单权益。
            assert len(ents) == 2
            assert sum(item["source_order_id"] == order_json["id"] for item in ents) == 1

            bad_order = client.post(
                f"/api/v1/orgs/{org_id}/orders", json={"plan_code": "cloud_starter", "provider": "sandbox"},
                headers={"Idempotency-Key": "live-bad-signature", "X-CSRF-Token": csrf},
            ).json()
            bad_headers, bad_body = SandboxProvider("test-sandbox-secret").callback(bad_order, "live-bad", "paid")
            bad_headers["X-Sandbox-Signature"] = "0" * 64
            rejected = client.post("/api/v1/payments/sandbox/callback", content=bad_body, headers=bad_headers)
            assert rejected.status_code == 401
            assert rejected.json()["code"] == "PAYMENT_SIGNATURE_INVALID"
            assert client.get(f"/api/v1/orgs/{org_id}/orders/{bad_order['id']}").json()["status"] == "pending"

            # 可用额度含试用叠加（3_300_000）；超支 1 token 也必须整笔拒绝、零扣减。
            insufficient = client.post(
                f"/api/v1/orgs/{org_id}/quota/token/consume", json={"amount": 3_300_001, "usage_id": "live-over"},
                headers={"X-CSRF-Token": csrf},
            )
            assert insufficient.status_code == 409
            assert insufficient.json()["code"] == "QUOTA_EXCEEDED"
            assert client.get(f"/api/v1/orgs/{org_id}/quota/balances?unit=token").json()["consumed"] == 0
    finally:
        server.should_exit = True
        thread.join(timeout=10)
        assert not thread.is_alive()
