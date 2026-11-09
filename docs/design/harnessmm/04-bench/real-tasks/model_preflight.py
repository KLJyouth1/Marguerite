#!/usr/bin/env python3
"""仅回环的模型接入预检：假凭证 401 + 流式首 token 与 usage 落库。"""

from __future__ import annotations

import asyncio
import hashlib
import json
import os
from pathlib import Path
import sqlite3
import sys
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from recovery_adapter import GatewayProcess, WsClient

HERE = Path(__file__).resolve().parent
RESULTS_ROOT = HERE.parent / "real-results"
FAKE_KEY = "sk-marguerite-preflight-invalid-not-a-secret"
PROMPT = "模型接入预检：请返回一段短文本。"
FAKE_USAGE = {"prompt_tokens": 11, "completion_tokens": 7, "total_tokens": 18}


def write_json(path: Path, value: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")


class LoopbackProvider:
    def __init__(self, mode: str):
        self.mode = mode
        self.requests: list[dict] = []
        self.first_token_emitted_at: str | None = None
        owner = self

        class Handler(BaseHTTPRequestHandler):
            def do_POST(self) -> None:
                length = int(self.headers.get("Content-Length", "0"))
                payload = json.loads(self.rfile.read(length) or b"{}")
                authorization = self.headers.get("Authorization", "")
                owner.requests.append({
                    "path": self.path,
                    "authorization_present": bool(authorization),
                    "fake_key_match": authorization == f"Bearer {FAKE_KEY}",
                    "content_type": self.headers.get("Content-Type"),
                    "request_model": payload.get("model"),
                    "stream_requested": payload.get("stream"),
                    "received_unix": time.time(),
                })
                if owner.mode == "reject":
                    body = json.dumps({"error": {"message": "Invalid API key (loopback fixture)", "type": "invalid_api_key", "code": "invalid_api_key"}}).encode("utf-8")
                    self.send_response(401)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)
                    return
                if payload.get("stream") is False:
                    body = json.dumps({
                        "id": "fake-nonstream-aux",
                        "object": "chat.completion",
                        "created": int(time.time()),
                        "model": "scripted-no-model",
                        "choices": [{"index": 0, "message": {"role": "assistant", "content": ""}, "finish_reason": "stop"}],
                    }, ensure_ascii=False).encode("utf-8")
                    self.send_response(200)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)
                    return
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.send_header("Cache-Control", "no-cache")
                self.end_headers()
                first = {
                    "id": "fake-stream",
                    "object": "chat.completion.chunk",
                    "created": int(time.time()),
                    "model": "scripted-no-model",
                    "choices": [{"index": 0, "delta": {"role": "assistant", "content": "FAKE_FIRST_TOKEN"}, "finish_reason": None}],
                }
                self.wfile.write(f"data: {json.dumps(first, ensure_ascii=False)}\n\n".encode("utf-8"))
                self.wfile.flush()
                owner.first_token_emitted_at = time.strftime("%Y-%m-%dT%H:%M:%S", time.gmtime()) + "Z"
                final = {
                    "id": "fake-stream",
                    "object": "chat.completion.chunk",
                    "created": int(time.time()),
                    "model": "scripted-no-model",
                    "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}],
                    "usage": FAKE_USAGE,
                }
                self.wfile.write(f"data: {json.dumps(final, ensure_ascii=False)}\n\n".encode("utf-8"))
                self.wfile.write(b"data: [DONE]\n\n")
                self.wfile.flush()

            def log_message(self, *_args) -> None:
                return

        self.server = ThreadingHTTPServer(("127.0.0.1", 0), Handler)
        self.thread = threading.Thread(target=self.server.serve_forever, daemon=True)

    @property
    def url(self) -> str:
        return f"http://127.0.0.1:{self.server.server_address[1]}/v1"

    def start(self) -> None:
        self.thread.start()

    def close(self) -> None:
        self.server.shutdown()
        self.server.server_close()
        self.thread.join(timeout=5)


class TimedWsClient(WsClient):
    def __init__(self, events_path: Path):
        super().__init__(events_path)
        self.first_token_perf: float | None = None
        self.first_token_event: dict | None = None

    async def recv(self, timeout: float) -> dict:
        frame = await super().recv(timeout)
        name = str(frame.get("event", ""))
        payload = frame.get("payload") or frame.get("data") or {}
        text = payload.get("text_delta") or payload.get("text") or payload.get("delta") or ""
        if self.first_token_perf is None and name.endswith(".text_delta") and str(text):
            self.first_token_perf = time.perf_counter()
            self.first_token_event = frame
        return frame


async def run_turn(client: WsClient, gateway: GatewayProcess, session: str, workspace: Path, timed: bool) -> dict:
    await client.connect(gateway.port, gateway.token, session)
    opened = await client.call("workspaces.open", {"path": str(workspace), "trusted": True}, timeout=15)
    workspace_id = (opened.get("payload") or {}).get("workspace", {}).get("id")
    if not workspace_id:
        raise RuntimeError(f"workspaces.open failed: {opened}")
    started = time.perf_counter()
    response = await client.call("chat.send", {"message": PROMPT, "sessionKey": session, "clientRequestId": f"cr-{session}", "clientMessageId": f"cm-{session}", "effort": "off", "workspaceId": workspace_id}, timeout=30)
    if not response.get("ok"):
        raise RuntimeError(f"chat.send rejected: {response}")
    task_id = (response.get("payload") or {}).get("task_id") or (response.get("payload") or {}).get("taskId")
    terminal = await client.wait_terminal(session, task_id, 45)
    result = {"accepted": response, "terminal": terminal, "task_id": task_id}
    if timed:
        result["ttft_ms"] = round((client.first_token_perf - started) * 1000, 3) if client.first_token_perf is not None else None
        result["first_token_event"] = client.first_token_event
    return result


def usage_rows(config_dir: Path, session: str) -> list[dict]:
    database = config_dir / "usage.db"
    if not database.is_file():
        return []
    connection = sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)
    try:
        rows = connection.execute("SELECT session, model, prompt_tokens, completion_tokens, total_tokens FROM usage_events WHERE session=? ORDER BY id", (session,)).fetchall()
    finally:
        connection.close()
    return [{"session": row[0], "model": row[1], "prompt_tokens": row[2], "completion_tokens": row[3], "total_tokens": row[4]} for row in rows]


def run_reject(run_dir: Path) -> dict:
    phase_dir = run_dir / "reject-invalid-key"
    workspace = phase_dir / "workspace"
    workspace.mkdir(parents=True, exist_ok=True)
    provider = LoopbackProvider("reject")
    provider.start()
    gateway = GatewayProcess(phase_dir, provider.url, workspace, api_key=FAKE_KEY)
    session = f"preflight-reject-{int(time.time() * 1000)}"
    try:
        gateway.start("reject")
        client = WsClient(phase_dir / "events.jsonl")
        turn = asyncio.run(run_turn(client, gateway, session, workspace, timed=False))
        terminal_text = json.dumps(turn["terminal"], ensure_ascii=False)
        passed = bool(
            len(provider.requests) >= 1
            and all(item["authorization_present"] and item["fake_key_match"] for item in provider.requests)
            and turn["terminal"].get("event", "").endswith(".error")
            and ("401" in terminal_text or "invalid_api_key" in terminal_text)
        )
        return {
            "passed": passed,
            "session": session,
            "provider_request_count": len(provider.requests),
            "provider_http_status": 401,
            "fake_key_reached_provider": all(item["fake_key_match"] for item in provider.requests),
            "terminal_event": turn["terminal"].get("event"),
            "terminal": turn["terminal"],
            "verdict": "REAL_WIRE_REACHED_LOOPBACK_PROVIDER" if passed else "WIRE_OR_ERROR_MISMATCH",
        }
    finally:
        gateway.stop()
        provider.close()
        write_json(phase_dir / "provider-requests.json", provider.requests)


def run_stream(run_dir: Path) -> dict:
    phase_dir = run_dir / "stream-usage"
    workspace = phase_dir / "workspace"
    workspace.mkdir(parents=True, exist_ok=True)
    provider = LoopbackProvider("stream")
    provider.start()
    gateway = GatewayProcess(phase_dir, provider.url, workspace, api_key=FAKE_KEY)
    session = f"preflight-stream-{int(time.time() * 1000)}"
    try:
        gateway.start("stream")
        client = TimedWsClient(phase_dir / "events.jsonl")
        turn = asyncio.run(run_turn(client, gateway, session, workspace, timed=True))
        rows = usage_rows(gateway.config_dir, session)
        token = next((row for row in rows if row["prompt_tokens"] == FAKE_USAGE["prompt_tokens"] and row["completion_tokens"] == FAKE_USAGE["completion_tokens"] and row["total_tokens"] == FAKE_USAGE["total_tokens"]), None)
        streaming_requests = [item for item in provider.requests if item["stream_requested"] is True]
        auxiliary_requests = [item for item in provider.requests if item["stream_requested"] is False]
        usage_ok = token is not None and sum(row["total_tokens"] for row in rows) == FAKE_USAGE["total_tokens"]
        passed = bool(
            len(streaming_requests) == 1
            and turn["terminal"].get("event", "").endswith(".done")
            and turn["ttft_ms"] is not None
            and usage_ok
        )
        return {
            "passed": passed,
            "session": session,
            "provider_request_count": len(provider.requests),
            "stream_request_count": len(streaming_requests),
            "nonstream_auxiliary_request_count": len(auxiliary_requests),
            "terminal_event": turn["terminal"].get("event"),
            "ttft_ms": turn["ttft_ms"],
            "ttft_status": "MEASURED" if turn["ttft_ms"] is not None else "NOT_MEASURABLE",
            "ttft_measurement_point": "adapter: chat.send call start -> first session.event.text_delta with non-empty text",
            "first_token_event": turn.get("first_token_event"),
            "fake_provider_first_token_emitted_at": provider.first_token_emitted_at,
            "usage_db_rows": rows,
            "token": token,
            "token_usage_source": "real product usage.db, fed by fake provider stream usage; values synthetic",
            "verdict": "TTFT_AND_USAGE_CAPTURED" if passed else "CAPTURE_MISSING",
        }
    finally:
        gateway.stop()
        provider.close()
        write_json(phase_dir / "provider-requests.json", provider.requests)


def main() -> int:
    run_id = f"preflight-{time.strftime('%Y%m%dT%H%M%SZ', time.gmtime())}"
    run_dir = RESULTS_ROOT / run_id
    run_dir.mkdir(parents=True, exist_ok=False)
    reject = run_reject(run_dir)
    stream = run_stream(run_dir)
    result = {
        "schema_version": "harnessmm-model-preflight/v1",
        "run_id": run_id,
        "demo": False,
        "measurement_class": "real_gateway_and_product_code_with_loopback_fake_provider",
        "external_network_used": False,
        "real_credentials_used": False,
        "fake_key_sha256_prefix": hashlib.sha256(FAKE_KEY.encode()).hexdigest()[:12],
        "reject_invalid_key": reject,
        "stream_usage": stream,
        "baseline_metrics_modified": False,
        "passed": reject["passed"] and stream["passed"],
    }
    write_json(run_dir / "model-preflight-result.json", result)
    report = f"""# 模型接入前回环预检 · {run_id}

> 真实网关与产品代码，fake provider 仅在 127.0.0.1；未使用真实凭证或外部网络。usage 数字为人工构造，不是模型成本，不进入 13 条基线。

| 探针 | 结果 | 证据 |
|---|---|---|
| 假 key 401 | {'PASS' if reject['passed'] else 'FAIL'} | 请求数={reject['provider_request_count']}；fake key 到达={reject['fake_key_reached_provider']}；终态={reject['terminal_event']} |
| 流式 TTFT | {'PASS' if stream['ttft_ms'] is not None else 'FAIL'} | TTFT={stream['ttft_ms']}ms；采集点={stream['ttft_measurement_point']} |
| usage 落库 | {'PASS' if stream['token'] else 'FAIL'} | 行={json.dumps(stream['token'], ensure_ascii=False)}；来源=usage.db |
"""
    (run_dir / "report.md").write_text(report, encoding="utf-8", newline="\n")
    print(json.dumps({"run_id": run_id, "passed": result["passed"], "reject": reject, "stream": stream, "result": str(run_dir / "model-preflight-result.json")}, ensure_ascii=False, indent=2), flush=True)
    return 0 if result["passed"] else 1


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    raise SystemExit(main())
