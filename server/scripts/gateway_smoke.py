#!/usr/bin/env python3
"""模型网关全链路真实冒烟：上游中转 → 模型发布 → 计费/扣费/记账 → 身份擦除。

真起 uvicorn（127.0.0.1 随机端口），用 httpx 走真实 socket；数据库全部落在临时目录，
不触碰生产数据。上游密钥**只从环境变量读取**（`SMOKE_UPSTREAM_KEY`），既不落盘也不打印。

覆盖的断言（每条都对应一个可失败的真契约）：
1. 渠道探测：用真实上游跑一次 `GET /v1/models`，确认 base_url + 凭证可用；
2. 身份擦除：`/v1/models` 与 `/v1/chat/completions`（含流式）都不出现上游 provider /
   model 字面量；回包 `model` 被改写成 public_id，`system_fingerprint` 改成自有指纹；
3. 模型发布：commerce 卡片（display_name / vendor=Marguerite）覆盖网关默认卡，
   别名解析后仍只暴露自有身份；
4. 计费闭环：预 → 结算 → 用量入账 → 额度/钱包一致（reconcile 无差额）；
5. 幂等：同一 Idempotency-Key 第二次返回 409，且不重复记账；
6. 失败退款：上游不存在模型时请求失败、预扣被释放、额度不增。

用法：
    cd server
    SMOKE_UPSTREAM_KEY=<deepseek-key> .venv/Scripts/python scripts/gateway_smoke.py
"""
from __future__ import annotations

import base64
import json
import os
from pathlib import Path
import socket
import subprocess
import sys
import tempfile
import threading
import time

SERVER_ROOT = Path(__file__).resolve().parents[1]
REPO_ROOT = SERVER_ROOT.parent
sys.path.insert(0, str(SERVER_ROOT))

PUBLIC_MODEL = "marguerite-chat-pro"
ALIAS = "nexus-pro"
FAIL_MODEL = "marguerite-chat-lite"
DISPLAY_NAME = "A6 NEXUS Pro"

# HARDCODED-CONSTANTS
# 冒烟脚本的时间预算与展示截断：脚本参数，集中命名便于按环境调。
DESKTOP_PROBE_TIMEOUT_SECONDS = 120
READY_POLL_SECONDS = 0.1
THREAD_JOIN_SECONDS = 5
TOPUP_MINOR = 10_000
ZERO = 0
DETAIL_SNIPPET_CHARS = 300
STDERR_SNIPPET_CHARS = 400


def free_port() -> int:
    with socket.socket(socket.AF_INET, socket.SOCK_STREAM) as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def configure_environment(base: Path, admin_token: str) -> dict[str, str]:
    from cryptography.hazmat.primitives.asymmetric.ed25519 import Ed25519PrivateKey
    from cryptography.hazmat.primitives.serialization import (
        Encoding,
        NoEncryption,
        PrivateFormat,
        PublicFormat,
    )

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
        "MARGUERITE_MULTITENANT_ENABLED": "true",
    }
    (base / "pages.json").write_text('["/index.html"]', encoding="utf-8")
    os.environ.update(env)
    # 身份擦除必须是默认行为：显式清掉开关，防止宿主环境把它打开导致断言失真。
    os.environ.pop("MGW_EXPOSE_UPSTREAM", None)
    return env


def run_desktop_probe(desktop_port: str, server_port: int, gateway_key: str, model: str, check) -> dict:
    """桌面端后端视角：让运行中的桌面网关 `providers.validate` 真实握手官网网关。"""
    probe = REPO_ROOT / "scripts" / "probe_published_model.cjs"
    if not probe.is_file():
        check(False, "DESKTOP_PROBE_MISSING", str(probe))
    env = {
        **os.environ,
        "DESKTOP_GATEWAY_PORT": desktop_port,
        "MGW_BASE": f"http://127.0.0.1:{server_port}/v1",
        "MGW_KEY": gateway_key,
        "MGW_MODEL": model,
    }
    completed = subprocess.run(
        ["node", str(probe)], capture_output=True, text=True, env=env, timeout=DESKTOP_PROBE_TIMEOUT_SECONDS, cwd=str(REPO_ROOT)
    )
    output = (completed.stdout or "").strip()
    check(bool(output), "DESKTOP_PROBE_NO_OUTPUT", (completed.stderr or "")[:STDERR_SNIPPET_CHARS])
    result = json.loads(output.splitlines()[-1])
    check(result.get("valid") is True, "DESKTOP_PROBE_INVALID", output[:500])
    check(int(result.get("modelsCount") or ZERO) >= 1, "DESKTOP_MODELS_NOT_VISIBLE", output[:DETAIL_SNIPPET_CHARS])
    return result


def main() -> int:
    upstream_key = os.environ.get("SMOKE_UPSTREAM_KEY", "").strip()
    if not upstream_key:
        print("[FAIL] 缺少 SMOKE_UPSTREAM_KEY（上游密钥只从环境变量读取）", file=sys.stderr)
        return 2
    admin_token = "smoke-admin-token-2026"
    base = Path(tempfile.mkdtemp(prefix="marguerite-gateway-smoke-"))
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

    evidence: dict = {"base_url": f"http://127.0.0.1:{port}", "steps": [], "temp_dir": str(base)}
    admin = {"Authorization": f"Bearer {admin_token}"}

    def note(step: str, payload: dict) -> None:
        evidence["steps"].append({"step": step, **payload})
        print(f"[ok] {step}: {json.dumps(payload, ensure_ascii=False)}")

    def check(condition: bool, code: str, detail: str) -> None:
        if not condition:
            raise AssertionError(f"{code}: {detail}")

    try:
        client = httpx.Client(base_url=evidence["base_url"], timeout=120)
        for _ in range(150):
            try:
                if client.get("/api/health").status_code == 200:
                    break
            except httpx.HTTPError:
                pass
            time.sleep(READY_POLL_SECONDS)
        else:
            raise RuntimeError("服务未在预期时间内就绪")
        note("health", client.get("/api/health").json())

        # ── 1. 账号 + 组织 + 试用（professional 档才有平台网关）──
        agreements = client.get("/api/eco/agreements?context=register").json()["items"]
        registered = client.post(
            "/api/v1/auth/register",
            json={
                "email": "smoke-owner@example.invalid",
                "password": "smoke-password-2026",
                "org_name": "NEXUS 冒烟组织",
                "device_name": "smoke",
                "agreements": [
                    {"code": item["code"], "version": item["version"]} for item in agreements
                ],
            },
        )
        check(registered.status_code in (200, 201), "REGISTER_FAILED", registered.text[:DETAIL_SNIPPET_CHARS])
        session = registered.json()
        org_id = ""
        for membership in session.get("memberships") or []:
            org_id = str(membership.get("org_id") or "")
            if org_id:
                break
        check(bool(org_id), "ORG_MISSING", json.dumps(session, ensure_ascii=False)[:DETAIL_SNIPPET_CHARS])
        note("registered", {"org_id": org_id, "user_id": session["user"]["id"]})

        trial = client.post(
            "/api/admin/billing/trials",
            headers=admin,
            json={"org_id": org_id, "plan_code": "cloud_pro", "days": 30},
        )
        check(trial.status_code == 200, "TRIAL_FAILED", trial.text[:DETAIL_SNIPPET_CHARS])
        note("trial_granted", {"plan": trial.json()["trial"]["plan_code"]})

        topup = client.post(
            "/api/gateway/admin/quota/topup",
            headers=admin,
            json={"org_id": org_id, "amount_minor": TOPUP_MINOR, "memo": "smoke topup"},
        )
        check(topup.status_code == 200, "TOPUP_FAILED", topup.text[:DETAIL_SNIPPET_CHARS])
        note("wallet_topup", {"amount_minor": TOPUP_MINOR})

        # ── 2. 上游渠道：企业授权形态（要求留授权凭据编号）──
        channel = client.post(
            "/api/gateway/admin/channels",
            headers=admin,
            json={
                "name": "生产上游 · 授权渠道",
                "kind": "openai_licensed",
                "provider": "deepseek",
                "base_url": "https://api.deepseek.com",
                "credential_kind": "env",
                "credential_ref": "SMOKE_UPSTREAM_KEY",
                "authorization_ref": "SMOKE-AUTH-2026-11",
                "models": [
                    {
                        "public_id": PUBLIC_MODEL,
                        "upstream_model": "deepseek-chat",
                        # 实测（2026-11-14）：DeepSeek 把 deepseek-chat 解析成
                        # deepseek-flash 返回。声明显式登记这个实际名，
                        # 身份校验才不会被上游改名误判成「串模型」。
                        "upstream_aliases": ["deepseek-flash"],
                        "version": "2026.11",
                        "display_name": "NEXUS Chat Pro",
                        "capabilities": {"stream": True, "tools": True, "context_window": 65536, "max_output": 8192},
                        "price": {
                            "currency": "CNY",
                            "input_micros_per_mtok": 2_000_000,
                            "output_micros_per_mtok": 8_000_000,
                            "cached_input_micros_per_mtok": 500_000,
                        },
                    },
                    {
                        # 故意指向不存在的上游模型：验证「上游不认账 → 失败退款」。
                        "public_id": FAIL_MODEL,
                        "upstream_model": "deepseek-chat-not-a-real-model",
                        "version": "2026.11",
                        "display_name": "NEXUS Chat Lite",
                        "price": {
                            "currency": "CNY",
                            "input_micros_per_mtok": 1_000_000,
                            "output_micros_per_mtok": 2_000_000,
                            "cached_input_micros_per_mtok": 0,
                        },
                    },
                ],
            },
        )
        check(channel.status_code in (200, 201), "CHANNEL_CREATE_FAILED", channel.text[:DETAIL_SNIPPET_CHARS])
        channel_row = channel.json()
        note("channel_created", {"channel_id": channel_row["id"], "models": [m["public_id"] for m in channel_row["models"]]})

        probe = client.post(f"/api/gateway/admin/channels/{channel_row['id']}/probe", headers=admin)
        check(probe.status_code == 200, "PROBE_HTTP_FAILED", probe.text[:DETAIL_SNIPPET_CHARS])
        probe_body = probe.json()
        check(probe_body.get("health", {}).get("ok") is True, "UPSTREAM_PROBE_FAILED", json.dumps(probe_body)[:DETAIL_SNIPPET_CHARS])
        note("channel_probe", {"ok": True, "latency_ms": probe_body["health"].get("latency_ms")})

        # ── 3. 签发网关密钥（只返回一次明文）──
        issued = client.post(
            "/api/gateway/admin/keys",
            headers=admin,
            json={"org_id": org_id, "name": "smoke-key", "allowed_models": [PUBLIC_MODEL, FAIL_MODEL]},
        )
        check(issued.status_code == 200, "KEY_ISSUE_FAILED", issued.text[:DETAIL_SNIPPET_CHARS])
        gateway_key = issued.json()["key"]
        tenant = {"Authorization": f"Bearer {gateway_key}"}
        note("key_issued", {"prefix": issued.json()["key_info"]["prefix"]})

        # ── 4. 对外模型目录：只允许自有身份 ──
        models = client.get("/v1/models", headers=tenant)
        check(models.status_code == 200, "MODELS_FAILED", models.text[:DETAIL_SNIPPET_CHARS])
        payload_text = models.text.lower()
        check("deepseek" not in payload_text, "UPSTREAM_IDENTITY_LEAK", "模型目录出现上游标识")
        ids = [item["id"] for item in models.json()["data"]]
        check(PUBLIC_MODEL in ids, "MODEL_NOT_LISTED", str(ids))
        note("models_listed", {"ids": ids})

        # ── 5. 非流式对话：身份改写 + 真实上游 ──
        chat = client.post(
            "/v1/chat/completions",
            headers={**tenant, "Idempotency-Key": "smoke-chat-1"},
            json={
                "model": PUBLIC_MODEL,
                "messages": [{"role": "user", "content": "只回复 OK 两个字母，不要标点。"}],
                "max_tokens": 16,
                "temperature": 0,
            },
        )
        check(chat.status_code == 200, "CHAT_FAILED", chat.text[:500])
        body = chat.json()
        check(bool(body.get("choices")), "CHAT_EMPTY", json.dumps(body, ensure_ascii=False)[:DETAIL_SNIPPET_CHARS])
        check(body.get("model") == PUBLIC_MODEL, "MODEL_IDENTITY_NOT_REWRITTEN", str(body.get("model")))
        fingerprint = str(body.get("system_fingerprint") or "")
        check(fingerprint.startswith("fp_marguerite_"), "FINGERPRINT_NOT_REWRITTEN", fingerprint)
        check("deepseek" not in json.dumps(body, ensure_ascii=False).lower(), "BODY_IDENTITY_LEAK", "回包出现上游标识")
        for header in ("x-marguerite-request-id", "x-marguerite-model", "x-marguerite-served-by"):
            check(header in chat.headers, "IDENTITY_HEADER_MISSING", header)
        check("x-marguerite-upstream-model" not in chat.headers, "UPSTREAM_HEADER_LEAK", "默认不得暴露上游")
        note(
            "chat_completed",
            {
                "model": body["model"],
                "fingerprint": fingerprint,
                "usage": body.get("usage"),
                "billing_state": chat.headers.get("x-marguerite-billing-state"),
            },
        )

        # ── 6. 幂等：同一 Idempotency-Key 第二次必须 409 且不重复记账 ──
        usage_before = client.get("/api/gateway/admin/usage", headers=admin, params={"org_id": org_id}).json()
        count_before = len(usage_before["data"])
        duplicate = client.post(
            "/v1/chat/completions",
            headers={**tenant, "Idempotency-Key": "smoke-chat-1"},
            json={"model": PUBLIC_MODEL, "messages": [{"role": "user", "content": "重放"}], "max_tokens": 8},
        )
        check(duplicate.status_code == 409, "IDEMPOTENCY_NOT_ENFORCED", duplicate.text[:DETAIL_SNIPPET_CHARS])
        check(duplicate.json()["error"]["code"] == "DUPLICATE_REQUEST", "IDEMPOTENCY_CODE", duplicate.text[:200])
        usage_after = client.get("/api/gateway/admin/usage", headers=admin, params={"org_id": org_id}).json()
        check(len(usage_after["data"]) == count_before, "DUPLICATE_BILLED", "重复请求产生了新用量行")
        note("idempotency", {"status": 409, "usage_rows": len(usage_after["data"])})

        # ── 7. 流式：分片里的 model 也必须是自有身份 ──
        chunks: list[str] = []
        stream_body = {
            "model": PUBLIC_MODEL,
            "messages": [{"role": "user", "content": "只回复 OK。"}],
            "max_tokens": 16,
            "temperature": 0,
            "stream": True,
        }
        with client.stream(
            "POST", "/v1/chat/completions", headers=tenant, json=stream_body
        ) as response:
            check(response.status_code == 200, "STREAM_HTTP_FAILED", str(response.status_code))
            for line in response.iter_lines():
                if not line:
                    continue
                chunks.append(line)
                if line.strip() == "data: [DONE]" or len(chunks) > 400:
                    break
        stream_text = "\n".join(chunks)
        check("deepseek" not in stream_text.lower(), "STREAM_IDENTITY_LEAK", "SSE 分片出现上游标识")
        check(PUBLIC_MODEL in stream_text, "STREAM_MODEL_MISSING", "SSE 分片缺少自有模型 id")
        note("stream_completed", {"lines": len(chunks), "done": "data: [DONE]" in stream_text})

        # ── 8. 失败退款：上游不存在模型 → 请求失败、预扣释放、额度不增 ──
        quota_before = client.get("/api/gateway/admin/quota", headers=admin, params={"org_id": org_id}).json()
        consumed_before = int(((quota_before.get("token") or {}).get("consumed")) or ZERO)
        wallet_before = int(((quota_before.get("wallet") or {}).get("balance_minor")) or ZERO)
        failed = client.post(
            "/v1/chat/completions",
            headers=tenant,
            json={"model": FAIL_MODEL, "messages": [{"role": "user", "content": "hi"}], "max_tokens": 8},
        )
        check(failed.status_code >= 400, "FAIL_MODEL_SHOULD_FAIL", failed.text[:DETAIL_SNIPPET_CHARS])
        quota_after = client.get("/api/gateway/admin/quota", headers=admin, params={"org_id": org_id}).json()
        consumed_after = int(((quota_after.get("token") or {}).get("consumed")) or ZERO)
        wallet_after = int(((quota_after.get("wallet") or {}).get("balance_minor")) or ZERO)
        check(consumed_after == consumed_before, "FAILED_REQUEST_CHARGED_QUOTA", f"{consumed_before} -> {consumed_after}")
        check(wallet_after == wallet_before, "FAILED_REQUEST_CHARGED_WALLET", f"{wallet_before} -> {wallet_after}")
        logs = client.get("/api/gateway/admin/logs", headers=admin, params={"org_id": org_id}).json()
        last = logs["requests"][0]
        check(last["status"] == "failed", "FAIL_LOG_MISSING", json.dumps(last, ensure_ascii=False)[:DETAIL_SNIPPET_CHARS])
        check(bool(last.get("error_code")), "FAIL_CODE_MISSING", json.dumps(last, ensure_ascii=False)[:DETAIL_SNIPPET_CHARS])
        note(
            "failure_refund",
            {
                "status": failed.status_code,
                "code": last.get("error_code"),
                "quota_consumed": consumed_after,
                "wallet_minor": wallet_after,
            },
        )

        # ── 9. 商业化：发布卡片 + 别名 + 对外目录显示名 ──
        card_payload = {
            "display_name": DISPLAY_NAME,
            "family": "nexus",
            "vendor": "Marguerite",
            "version": "2026.11",
            "release_stage": "ga",
            "context_window": 65536,
            "max_output": 8192,
            "capabilities": ["stream", "tools"],
            "highlights": ["低延迟", "长上下文"],
            "pricing": {
                "input_micros_per_mtok": 2_000_000,
                "output_micros_per_mtok": 8_000_000,
                "cached_input_micros_per_mtok": 500_000,
            },
        }
        # 种子库已带同名演示卡片：存在就更新，不存在才创建（重跑脚本必须幂等）。
        existing_ids = {item["id"] for item in client.get("/api/commerce/admin/models", headers=admin).json()["data"]}
        if PUBLIC_MODEL in existing_ids:
            saved = client.put(f"/api/commerce/admin/models/{PUBLIC_MODEL}", headers=admin, json=card_payload)
            check(saved.status_code == 200, "MODEL_CARD_UPDATE_FAILED", saved.text[:DETAIL_SNIPPET_CHARS])
        else:
            created = client.post(
                "/api/commerce/admin/models", headers=admin, json={"id": PUBLIC_MODEL, **card_payload}
            )
            check(created.status_code == 201, "MODEL_CARD_CREATE_FAILED", created.text[:DETAIL_SNIPPET_CHARS])
        published = client.post(
            f"/api/commerce/admin/models/{PUBLIC_MODEL}/status",
            headers=admin,
            json={"status": "published"},
        )
        check(published.status_code == 200, "MODEL_PUBLISH_FAILED", published.text[:DETAIL_SNIPPET_CHARS])
        alias = client.post(
            f"/api/commerce/admin/models/{PUBLIC_MODEL}/aliases",
            headers=admin,
            json={"alias": ALIAS, "note": "冒烟别名"},
        )
        check(alias.status_code in (200, 201), "ALIAS_FAILED", alias.text[:DETAIL_SNIPPET_CHARS])
        store_models = client.get("/api/store/models").json()["data"]
        card = next((item for item in store_models if item["id"] == PUBLIC_MODEL), None)
        check(card is not None, "STORE_CARD_MISSING", str([m["id"] for m in store_models]))
        check(card.get("display_name") == DISPLAY_NAME, "STORE_NAME_MISMATCH", str(card.get("display_name")))
        check("deepseek" not in json.dumps(card, ensure_ascii=False).lower(), "STORE_IDENTITY_LEAK", "商店卡片出现上游标识")
        note("model_published", {"id": PUBLIC_MODEL, "display_name": card["display_name"], "alias": ALIAS})

        # 别名走一次真实对话：对外仍只看到 public_id。
        aliased = client.post(
            "/v1/chat/completions",
            headers={**tenant, "Idempotency-Key": "smoke-chat-alias"},
            json={"model": ALIAS, "messages": [{"role": "user", "content": "只回复 OK。"}], "max_tokens": 16, "temperature": 0},
        )
        check(aliased.status_code == 200, "ALIAS_CHAT_FAILED", aliased.text[:DETAIL_SNIPPET_CHARS])
        check(aliased.json().get("model") == PUBLIC_MODEL, "ALIAS_MODEL_IDENTITY", aliased.text[:200])
        note("alias_resolved", {"alias": ALIAS, "model": aliased.json()["model"]})

        # ── 10. 计费/记账对账 ──
        usage = client.get("/api/gateway/admin/usage", headers=admin, params={"org_id": org_id}).json()
        rows = usage["data"]
        check(len(rows) >= 2, "USAGE_ROWS_MISSING", str(len(rows)))
        billed = rows[0]
        check(int(billed["total_tokens"]) > 0, "USAGE_TOKENS_ZERO", json.dumps(billed, ensure_ascii=False)[:DETAIL_SNIPPET_CHARS])
        check(int(billed["amount_micros"]) > 0, "USAGE_AMOUNT_ZERO", json.dumps(billed, ensure_ascii=False)[:DETAIL_SNIPPET_CHARS])
        check(billed["public_model"] == PUBLIC_MODEL, "USAGE_PUBLIC_MODEL", str(billed["public_model"]))
        # 身份擦除只对外：内部审计必须留下**实际**服务名（声明 + 别名集合内）。
        check(
            billed["upstream_model"] in {"deepseek-chat", "deepseek-flash"},
            "SERVED_MODEL_NOT_RECORDED",
            str(billed["upstream_model"]),
        )
        reconcile = usage["reconcile"]
        check(int(reconcile.get("delta_minor") or ZERO) == 0, "RECONCILE_DELTA", json.dumps(reconcile, ensure_ascii=False)[:STDERR_SNIPPET_CHARS])
        quota = client.get("/api/gateway/admin/quota", headers=admin, params={"org_id": org_id}).json()
        overview = client.get("/api/gateway/admin/overview", headers=admin).json()
        note(
            "billing_reconciled",
            {
                "requests_24h": overview["requests_24h"],
                "tokens_24h": overview["tokens_24h"],
                "amount_micros_24h": overview["amount_micros_24h"],
                "success_rate_24h": round(overview["success_rate_24h"], 4),
                "quota_consumed": (quota.get("token") or {}).get("consumed"),
                "wallet_balance_minor": (quota.get("wallet") or {}).get("balance_minor"),
                "reconcile": reconcile,
            },
        )

        evidence["ok"] = True
        # ── 11. 桌面端视角：发布的模型能否被桌面后端真实握手 ──
        desktop_port = os.environ.get("DESKTOP_GATEWAY_PORT", "").strip()
        if desktop_port:
            probe_result = run_desktop_probe(desktop_port, port, gateway_key, PUBLIC_MODEL, check)
            note("desktop_model_validated", probe_result)
        else:
            note("desktop_probe_skipped", {"reason": "DESKTOP_GATEWAY_PORT 未设置"})
        evidence_path = base / "gateway-smoke-evidence.json"
        evidence_path.write_text(json.dumps(evidence, ensure_ascii=False, indent=2), encoding="utf-8")
        print(f"\n[PASS] 网关全链路冒烟通过；证据：{evidence_path}")
        return 0
    except AssertionError as exc:
        print(f"\n[FAIL] {exc}", file=sys.stderr)
        return 1
    except Exception as exc:  # noqa: BLE001 - 冒烟失败要把原始错误带出来
        print(f"\n[FAIL] {type(exc).__name__}: {exc}", file=sys.stderr)
        return 3
    finally:
        client.close()
        server.should_exit = True
        thread.join(timeout=THREAD_JOIN_SECONDS)


if __name__ == "__main__":
    sys.exit(main())
