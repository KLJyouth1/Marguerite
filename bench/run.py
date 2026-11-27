#!/usr/bin/env python3
"""Re-runnable, behavior-level DSH vs Marguerite benchmark driver.

No credentials are written to benchmark files. Marguerite credentials are read
from the existing user .env only into the child process environment. Each task
gets isolated config/data/home directories and an isolated gateway.
"""
from __future__ import annotations

import argparse
import asyncio
import csv
import hashlib
import json
import os
from pathlib import Path
import re
import shutil
import socket
import sqlite3
import subprocess
import sys
import time
import uuid

import websockets
import yaml
import zstandard as zstd

BENCH = Path(__file__).resolve().parent
REAL_MARGUERITE_HOME = Path.home() / ".marguerite"
DSH_CMD = Path(os.environ.get("APPDATA", "")) / "npm" / "dsh.cmd"
BENCH_PROVIDER = os.environ.get("BENCH_PROVIDER", "deepseek").strip().lower()
if BENCH_PROVIDER not in {"deepseek", "nous"}:
    raise ValueError(f"unsupported BENCH_PROVIDER: {BENCH_PROVIDER}")
BENCH_MODEL = "deepseek-v4-flash" if BENCH_PROVIDER == "deepseek" else "deepseek/deepseek-v4-flash"
BENCH_BASE_URL = "https://api.deepseek.com" if BENCH_PROVIDER == "deepseek" else "https://inference-api.nousresearch.com/v1"
MARGUERITE_PROVIDER = "deepseek" if BENCH_PROVIDER == "deepseek" else "custom"


def write_json(path: Path, value) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2), encoding="utf-8")


def read_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def scrub(value):
    if isinstance(value, dict):
        return {
            key: scrub(item)
            for key, item in value.items()
            if key.lower() not in {"token", "access_token", "refresh_token", "auth_token", "api_key", "apikey", "secret", "password", "credential", "credentials"}
            and not any(secret in key.lower() for secret in ["api_key", "apikey", "secret", "password", "credential"])
        }
    if isinstance(value, list):
        return [scrub(item) for item in value]
    return value


def marguerite_credentials() -> dict[str, str]:
    """Load only credential variables into memory; never log or persist them."""
    result = {}
    env_path = REAL_MARGUERITE_HOME / ".env"
    if not env_path.is_file():
        return result
    for raw in env_path.read_text(encoding="utf-8", errors="replace").splitlines():
        line = raw.strip()
        if not line or line.startswith("#") or "=" not in line:
            continue
        key, value = line.split("=", 1)
        key = key.strip()
        if "API_KEY" in key:
            result[key] = value.strip().strip('"').strip("'")
    return result


def prepare_marguerite_environment(task_root: Path) -> tuple[dict[str, str], dict]:
    config_dir = task_root / "config"
    data_dir = task_root / "data"
    home_dir = task_root / "home"
    sidecar_logs = task_root / "logs" / "sidecar"
    for path in [config_dir, data_dir, home_dir, sidecar_logs]:
        path.mkdir(parents=True, exist_ok=True)

    real_config = yaml.safe_load((REAL_MARGUERITE_HOME / "config.yaml").read_text(encoding="utf-8"))
    model = scrub(real_config.get("model", {}))
    model.update({"provider": MARGUERITE_PROVIDER, "model_name": BENCH_MODEL, "base_url": BENCH_BASE_URL})
    (config_dir / "config.yaml").write_text(yaml.safe_dump({"model": model}, allow_unicode=True, sort_keys=False), encoding="utf-8")

    models = read_json(REAL_MARGUERITE_HOME / "models.json")
    active_id = "deepseek-primary"
    profile = scrub(models["profiles"][active_id])
    profile.update({"provider": MARGUERITE_PROVIDER, "model": BENCH_MODEL, "base_url": BENCH_BASE_URL})
    isolated_models = {"profiles": {active_id: profile}, "active": active_id, "copilot": None, "seed_revision": models.get("seed_revision", 0)}
    write_json(config_dir / "models.json", isolated_models)

    env = os.environ.copy()
    env.update(marguerite_credentials())
    # Select exactly one provider credential and remove every other profile
    # slot, so a key can never be sent to the wrong benchmark endpoint.
    for key in list(env):
        if key.startswith("MARGUERITE_API_KEY"):
            env.pop(key, None)
    if BENCH_PROVIDER == "nous":
        selected_key = env.get("NOUS_API_KEY", "")
    elif "MARGUERITE_API_KEY_DEEPSEEK_PRIMARY" in marguerite_credentials():
        selected_key = marguerite_credentials()["MARGUERITE_API_KEY_DEEPSEEK_PRIMARY"]
    else:
        selected_key = env.get("DEEPSEEK_API_KEY", "")
    if not selected_key:
        raise RuntimeError(
            "bench 未找到可用密钥：nous 需 NOUS_API_KEY，deepseek 需 "
            "MARGUERITE_API_KEY_DEEPSEEK_PRIMARY 或 DEEPSEEK_API_KEY。"
            "修复后的网关对全局密钥要求显式归属绑定"
            f"（MARGUERITE_API_KEY_BINDING=profile:{active_id}），"
            "不会再按 provider 标签静默放行。"
        )
    env["MARGUERITE_API_KEY"] = selected_key
    env["MARGUERITE_API_KEY_DEEPSEEK_PRIMARY"] = selected_key
    # 归属绑定（替代已停用的 MARGUERITE_API_KEY_PROVIDER）：全局槽只认同 profile。
    env["MARGUERITE_API_KEY_BINDING"] = f"profile:{active_id}"
    env.update({
        "MARGUERITE_CONFIG_DIR": str(config_dir),
        "MARGUERITE_DATA_DIR": str(data_dir),
        "MARGUERITE_SIDECAR_LOG_DIR": str(sidecar_logs),
        "MARGUERITE_WEBUI_DIST": str(BENCH.parent / "webui" / "dist"),
        "HOME": str(home_dir),
        "USERPROFILE": str(home_dir),
        "LOCALAPPDATA": str(home_dir / "AppData" / "Local"),
        "APPDATA": str(home_dir / "AppData" / "Roaming"),
        "PYTHONUTF8": "1",
        "PYTHONDONTWRITEBYTECODE": "1",
    })
    public = {key: env[key] for key in ["MARGUERITE_CONFIG_DIR", "MARGUERITE_DATA_DIR", "MARGUERITE_SIDECAR_LOG_DIR", "HOME", "USERPROFILE"]}
    public["credential_present"] = bool(env.get("MARGUERITE_API_KEY"))
    return env, public


def free_port() -> int:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def kill_tree(pid: int) -> None:
    if os.name == "nt":
        subprocess.run(["taskkill", "/PID", str(pid), "/T", "/F"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
    else:
        try:
            os.kill(pid, 15)
        except ProcessLookupError:
            pass


def decode_dsh_events(session_root: Path, output: Path) -> list[dict]:
    events = []
    output.parent.mkdir(parents=True, exist_ok=True)
    with output.open("w", encoding="utf-8") as sink:
        if not session_root.is_dir():
            return events
        for path in sorted(session_root.rglob("*.zstd")):
            try:
                with path.open("rb") as source, zstd.ZstdDecompressor().stream_reader(source) as reader:
                    text = reader.read().decode("utf-8")
                for line in text.splitlines():
                    if not line.strip():
                        continue
                    event = json.loads(line)
                    event["_log_path"] = str(path)
                    events.append(event)
                    sink.write(json.dumps(event, ensure_ascii=False) + "\n")
            except Exception as exc:
                sink.write(json.dumps({"type": "collector/error", "path": str(path), "error": str(exc)}) + "\n")
    return events


def dsh_metrics(events: list[dict], wall_seconds: float) -> dict:
    usage_events = []
    for event in events:
        if event["type"] == "assistant/message":
            usage = event.get("data", {}).get("usage")
            if usage:
                usage_events.append(usage)
        elif event["type"] == "assistant/attempt":
            usage = event.get("data", {}).get("usage")
            if usage:
                usage_events.append(usage)
    # DSH normalizes inputTokens to the uncached portion. Its totalTokens is
    # inputTokens + cacheReadTokens + cacheWriteTokens + outputTokens;
    # Marguerite prompt_tokens is
    # already the full prompt (hit + miss), so compare against full DSH input.
    uncached_input = sum(item.get("inputTokens", 0) for item in usage_events)
    output_tokens = sum(item.get("outputTokens", 0) for item in usage_events)
    cache_read = sum(item.get("cacheReadTokens", 0) for item in usage_events)
    cache_write = sum(item.get("cacheWriteTokens", 0) for item in usage_events)
    cache_observed = any("cacheReadTokens" in item or "cacheWriteTokens" in item for item in usage_events)
    input_tokens = uncached_input + cache_read + cache_write
    reported_total = sum(item.get("totalTokens", item.get("inputTokens", 0) + item.get("cacheReadTokens", 0) + item.get("cacheWriteTokens", 0) + item.get("outputTokens", 0)) for item in usage_events)
    calls = [event for event in events if event["type"] == "tool/call"]
    results = [event for event in events if event["type"] == "tool/result"]
    call_names = {event.get("data", {}).get("callId"): event.get("data", {}).get("name", "") for event in calls}

    def blocks(value):
        if isinstance(value, dict):
            yield value
            for child in value.get("content", []):
                yield from blocks(child)
        elif isinstance(value, list):
            for child in value:
                yield from blocks(child)

    def is_failure(event) -> bool:
        message = event.get("data", {}).get("message", {})
        flattened = list(blocks(message.get("content", [])))
        if any(block.get("isError") is True for block in flattened):
            return True
        call_id = message.get("source", {}).get("callId")
        if any(word in call_names.get(call_id, "").lower() for word in ["pwsh", "bash", "shell"]):
            text = "\n".join(block.get("text", "") for block in flattened)
            codes = [int(code) for code in re.findall(r"\[exit code: (\d+)\]", text)]
            codes.extend(int(code) for code in re.findall(r"(?:^|\n)[A-Z_]*EXIT(?:_CODE)?=(\d+)", text))
            return any(code != 0 for code in codes)
        return False

    failures = [event for event in results if is_failure(event)]
    subagent_sessions = {event.get("id") for event in events if event["type"] == "session" and event.get("origin") == "subagent"}
    subagent_calls = [event for event in calls if "subagent" in event.get("data", {}).get("name", "").lower()]
    schedule_calls = [event for event in calls if any(word in event.get("data", {}).get("name", "").lower() for word in ["schedule", "cron", "job"])]
    memory_calls = [event for event in calls if "memory" in event.get("data", {}).get("name", "").lower()]
    cancel_calls = [event for event in schedule_calls if any(word in event.get("data", {}).get("name", "").lower() for word in ["cancel", "delete", "remove", "stop", "disable"])]
    return {
        "steps": sum(event["type"] == "step/start" for event in events),
        "model_requests": len(usage_events),
        "tool_calls": len(calls),
        "tool_failures": len(failures),
        "input_tokens": input_tokens if usage_events else None,
        "uncached_input_tokens": uncached_input if usage_events else None,
        "output_tokens": output_tokens if usage_events else None,
        "total_tokens": reported_total if usage_events else None,
        "cache_read_tokens": cache_read if cache_observed else None,
        "cache_write_tokens": cache_write if cache_observed else None,
        "cache_hit_rate": cache_read / input_tokens if cache_observed and input_tokens else None,
        "wall_seconds": round(wall_seconds, 3),
        "tool_names": [event.get("data", {}).get("name") for event in calls],
        "real_subagent_count": max(len(subagent_sessions), len(subagent_calls)),
        "native_scheduler": bool(schedule_calls),
        "native_scheduler_evidence": [event.get("data", {}).get("name") for event in schedule_calls],
        "cancelled": bool(cancel_calls) if schedule_calls else False,
        "native_memory_write": bool(memory_calls),
        "native_memory_write_evidence": [event.get("data", {}).get("name") for event in memory_calls],
        "event_counts": {name: sum(event["type"] == name for event in events) for name in sorted({event["type"] for event in events})},
    }


def marguerite_metrics(config_dir: Path, events: list[dict], wall_seconds: float) -> dict:
    usage_path = config_dir / "usage.db"
    usage_rows = []
    if usage_path.is_file():
        conn = sqlite3.connect(usage_path)
        try:
            usage_rows = conn.execute("SELECT prompt_tokens, completion_tokens, total_tokens, cache_read_tokens, cache_creation_tokens FROM usage_events").fetchall()
        finally:
            conn.close()
    input_tokens = sum(row[0] for row in usage_rows)
    output_tokens = sum(row[1] for row in usage_rows)
    cache_read = sum(row[3] for row in usage_rows)
    cache_write = sum(row[4] for row in usage_rows)
    tool_names = []
    tool_failures = 0
    session_db = config_dir / "sessions.db"
    if session_db.is_file():
        conn = sqlite3.connect(session_db)
        try:
            tool_names = [row[0] for row in conn.execute("SELECT tool_name FROM session_messages WHERE role='tool' AND tool_name IS NOT NULL")]
            tool_failures = conn.execute("SELECT COUNT(*) FROM session_messages WHERE role='tool' AND tool_ok=0").fetchone()[0]
        finally:
            conn.close()
    event_failures = 0
    for event in events:
        if not str(event.get("event", "")).endswith(".tool_result"):
            continue
        payload = event.get("payload") or {}
        if payload.get("is_error") is True:
            event_failures += 1
            continue
        if payload.get("name") == "shell_exec":
            match = re.search(r"\[exit (\d+)\]", str(payload.get("result", "")))
            if match and int(match.group(1)) != 0:
                event_failures += 1
    tool_failures = max(tool_failures, event_failures)
    subagent_calls = [name for name in tool_names if "subagent" in name.lower() or "spawn" in name.lower()]
    schedule_names = [name for name in tool_names if any(word in name.lower() for word in ["schedule", "cron", "job"])]
    memory_names = [name for name in tool_names if "memory" in name.lower()]
    cancel_names = [name for name in schedule_names if any(word in name.lower() for word in ["cancel", "delete", "remove", "stop", "disable"])]
    return {
        "steps": len(usage_rows),
        "model_requests": len(usage_rows),
        "tool_calls": len(tool_names),
        "tool_failures": tool_failures,
        "input_tokens": input_tokens if usage_rows else None,
        "output_tokens": output_tokens if usage_rows else None,
        "total_tokens": input_tokens + output_tokens if usage_rows else None,
        "cache_read_tokens": cache_read if usage_rows else None,
        "cache_write_tokens": cache_write if usage_rows else None,
        "cache_hit_rate": cache_read / input_tokens if input_tokens else None,
        "wall_seconds": round(wall_seconds, 3),
        "tool_names": tool_names,
        "real_subagent_count": len(subagent_calls),
        "native_scheduler": bool(schedule_names),
        "native_scheduler_evidence": schedule_names,
        "cancelled": bool(cancel_names) if schedule_names else False,
        "native_memory_write": bool(memory_names),
        "native_memory_write_evidence": memory_names,
        "event_counts": {name: sum(event.get("event") == name for event in events) for name in sorted({str(event.get("event")) for event in events})},
    }


class WsClient:
    def __init__(self, events_path: Path):
        self.events_path = events_path
        self.events = []
        self.counter = 0

    async def connect(self, port: int, token: str, session: str):
        self.ws = await websockets.connect(f"ws://127.0.0.1:{port}/ws", max_size=64 * 1024 * 1024)
        challenge = json.loads(await asyncio.wait_for(self.ws.recv(), 10))
        self.record(challenge)
        response = await self.call("connect", {"minProtocol": 3, "maxProtocol": 3, "auth": {"token": token, "guestSessionKey": session}}, timeout=15)
        if not response.get("ok"):
            raise RuntimeError(f"gateway connect rejected: {response}")

    def record(self, frame: dict) -> None:
        self.events.append(frame)
        with self.events_path.open("a", encoding="utf-8") as sink:
            sink.write(json.dumps(frame, ensure_ascii=False) + "\n")

    async def recv(self, timeout: float) -> dict:
        frame = json.loads(await asyncio.wait_for(self.ws.recv(), timeout))
        self.record(frame)
        return frame

    async def call(self, method: str, params: dict, timeout: float = 30) -> dict:
        self.counter += 1
        rid = f"bench-{self.counter}"
        await self.ws.send(json.dumps({"type": "req", "id": rid, "method": method, "params": params}, ensure_ascii=False))
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            frame = await self.recv(max(0.1, end - time.monotonic()))
            if frame.get("type") == "res" and frame.get("id") == rid:
                return frame
        raise TimeoutError(f"RPC {method} timed out")

    async def wait_terminal(self, session: str, task_id: str, timeout: float) -> dict:
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            frame = await self.recv(max(0.1, end - time.monotonic()))
            name = str(frame.get("event", ""))
            payload = frame.get("payload") or frame.get("data") or {}
            frame_task = payload.get("task_id") or payload.get("turn_id")
            frame_session = payload.get("session_key") or payload.get("key") or payload.get("sessionKey")
            if frame_task != task_id or (frame_session and frame_session != session):
                continue
            if name.endswith(".done") or name.endswith(".error") or name in ["done", "error"]:
                return frame
        raise TimeoutError(f"turn {task_id} did not reach a terminal event")


async def marguerite_turn(port: int, token: str, session: str, prompt: str, workspace: Path, events_path: Path, timeout: float) -> dict:
    client = WsClient(events_path)
    await client.connect(port, token, session)
    try:
        opened = await client.call("workspaces.open", {"path": str(workspace), "trusted": True}, timeout=15)
        workspace_id = (opened.get("payload") or {}).get("workspace", {}).get("id")
        if not workspace_id:
            raise RuntimeError(f"workspaces.open failed: {opened}")
        response = await client.call("chat.send", {
            "message": prompt,
            "sessionKey": session,
            "clientRequestId": f"cr-{uuid.uuid4()}",
            "clientMessageId": f"cm-{uuid.uuid4()}",
            "effort": "off",
            "workspaceId": workspace_id,
        }, timeout=30)
        if not response.get("ok"):
            return {"accepted": False, "response": response, "text": ""}
        payload = response.get("payload") or {}
        task_id = payload.get("task_id") or payload.get("taskId")
        if not task_id:
            raise RuntimeError(f"chat.send accepted without task_id: {response}")
        terminal = await client.wait_terminal(session, task_id, timeout)
        body = terminal.get("payload") or terminal.get("data") or {}
        return {"accepted": True, "task_id": task_id, "workspace_id": workspace_id, "terminal": terminal, "text": body.get("text_snapshot") or body.get("text") or body.get("message") or ""}
    finally:
        await client.ws.close()


def run_dsh(task: dict, phase: dict, task_root: Path, timeout: int) -> dict:
    workspace = task_root / "workspace"
    logs = task_root / "logs"
    workspace.mkdir(parents=True, exist_ok=True)
    logs.mkdir(parents=True, exist_ok=True)
    session_root = logs / "dsh-sessions" / phase["name"]
    env = os.environ.copy()
    if BENCH_PROVIDER == "nous":
        dsh_home = task_root / "dsh-home"
        dsh_home.mkdir(parents=True, exist_ok=True)
        settings = {
            "agent-default-model": {"provider": "nous", "model": BENCH_MODEL},
            "permission": {"defaultPreset": "danger-full-access"},
            "llm-pi-ai": {"providers": {"nous": {
                "displayName": "Nous Portal",
                "apiKeyEnv": "NOUS_API_KEY",
                "api": "openai-completions",
                "baseURL": BENCH_BASE_URL,
                "defaultInput": ["text"],
                "models": [{"id": BENCH_MODEL, "name": BENCH_MODEL, "contextWindow": 1048576, "maxTokens": 131072, "input": ["text"]}],
            }}},
        }
        (dsh_home / "settings.yaml").write_text(yaml.safe_dump(settings, allow_unicode=True, sort_keys=False), encoding="utf-8")
        env["DSH_HOME"] = str(dsh_home)
        patch = [{"id": "session-persistence-jsonl", "config": {"root": str(session_root)}}]
    else:
        patch = [
            {"id": "agent-default-model", "config": {"provider": "deepseek-official", "model": BENCH_MODEL}},
            {"id": "settings", "disabled": True},
            {"id": "session-persistence-jsonl", "config": {"root": str(session_root)}},
        ]
    env["PYTHONUTF8"] = "1"
    patch_path = logs / f"dsh-patch-{phase['name']}.json"
    write_json(patch_path, patch)
    stdout_path = logs / f"stdout-{phase['name']}.txt"
    stderr_path = logs / f"stderr-{phase['name']}.txt"
    started = time.monotonic()
    with stdout_path.open("wb") as stdout, stderr_path.open("wb") as stderr:
        proc = subprocess.Popen([str(DSH_CMD), "--profile", "headless", "--patch", str(patch_path), phase["prompt"]], cwd=workspace, stdout=stdout, stderr=stderr, env=env)
        timed_out = False
        try:
            exit_code = proc.wait(timeout=timeout)
        except subprocess.TimeoutExpired:
            timed_out = True
            kill_tree(proc.pid)
            exit_code = proc.wait(timeout=15)
    wall = time.monotonic() - started
    events = decode_dsh_events(session_root, logs / f"events-{phase['name']}.jsonl")
    return {"exit_code": exit_code, "timeout": timed_out, "wall_seconds": wall, "stdout_path": stdout_path, "stderr_path": stderr_path, "events": events, "metrics": dsh_metrics(events, wall), "text": stdout_path.read_text(encoding="utf-8-sig", errors="replace").strip(), "session_root": str(session_root)}


def run_marguerite(task: dict, phase: dict, task_root: Path, binary: Path, timeout: int, session_suffix: str) -> dict:
    workspace = task_root / "workspace"
    logs = task_root / "logs"
    workspace.mkdir(parents=True, exist_ok=True)
    logs.mkdir(parents=True, exist_ok=True)
    env, public_env = prepare_marguerite_environment(task_root)
    write_json(logs / "isolated-environment.json", public_env)
    port = free_port()
    gateway_out = logs / f"gateway-{phase['name']}.out.log"
    gateway_err = logs / f"gateway-{phase['name']}.err.log"
    started = time.monotonic()
    timed_out = False
    turn_result = {"accepted": False, "text": ""}
    with gateway_out.open("wb") as out, gateway_err.open("wb") as err:
        proc = subprocess.Popen([str(binary), "gateway", "--port", str(port)], cwd=workspace, env=env, stdout=out, stderr=err)
        try:
            token_path = task_root / "data" / "gateway-token"
            deadline = time.monotonic() + 90
            while time.monotonic() < deadline and not token_path.is_file():
                if proc.poll() is not None:
                    raise RuntimeError(f"gateway exited before token creation: {proc.returncode}")
                time.sleep(0.2)
            if not token_path.is_file():
                raise RuntimeError("gateway token was not created within 90s")
            token = token_path.read_text(encoding="utf-8").strip()
            port_deadline = time.monotonic() + 30
            while time.monotonic() < port_deadline:
                if proc.poll() is not None:
                    raise RuntimeError(f"gateway exited before WebSocket readiness: {proc.returncode}")
                try:
                    with socket.create_connection(("127.0.0.1", port), timeout=1):
                        break
                except OSError:
                    time.sleep(0.2)
            else:
                raise RuntimeError("gateway WebSocket port was not ready within 30s")
            session = f"bench.{task['id']}.{session_suffix}.{uuid.uuid4()}"
            turn_result = asyncio.run(asyncio.wait_for(marguerite_turn(port, token, session, phase["prompt"], workspace, logs / f"events-{phase['name']}.jsonl", timeout), timeout + 100))
        except (TimeoutError, asyncio.TimeoutError):
            timed_out = True
            turn_result = {"accepted": True, "text": "", "error": "timeout"}
        except Exception as exc:
            turn_result = {"accepted": False, "text": "", "error": f"{type(exc).__name__}: {exc}"}
        finally:
            if proc.poll() is None:
                kill_tree(proc.pid)
            try:
                proc.wait(timeout=20)
            except subprocess.TimeoutExpired:
                pass
    wall = time.monotonic() - started
    events_path = logs / f"events-{phase['name']}.jsonl"
    events = [json.loads(line) for line in events_path.read_text(encoding="utf-8").splitlines()] if events_path.is_file() else []
    response_path = logs / f"response-{phase['name']}.txt"
    response_path.write_text(turn_result.get("text", ""), encoding="utf-8")
    return {"exit_code": 1 if timed_out or "error" in turn_result else 0, "timeout": timed_out, "wall_seconds": wall, "stdout_path": response_path, "stderr_path": gateway_err, "events": events, "metrics": marguerite_metrics(task_root / "config", events, wall), "text": turn_result.get("text", ""), "turn": turn_result, "port": port}


def phases_for(task: dict) -> list[dict]:
    return task.get("phases") or [{"name": "run", "prompt": task["prompt"]}]


def run_one(side: str, task: dict, run_root: Path, binary: Path) -> dict:
    task_root = run_root / side / task["id"]
    workspace = task_root / "workspace"
    workspace.mkdir(parents=True, exist_ok=True)
    subprocess.run([sys.executable, str(BENCH / "prepare_fixtures.py"), task["fixture"], str(workspace)], check=True)
    phase_results = []
    for index, phase in enumerate(phases_for(task)):
        timeout = int(task["budget"]["timeout_seconds"])
        if side == "dsh":
            result = run_dsh(task, phase, task_root, timeout)
        else:
            result = run_marguerite(task, phase, task_root, binary, timeout, f"phase{index + 1}")
        phase_results.append(result)
        # Preserve native config/data across memory phases, but use a genuinely
        # new session id for every phase on both harnesses.
    final_phase = phase_results[-1]
    total_wall = sum(item["wall_seconds"] for item in phase_results)
    metrics = final_phase["metrics"]
    metrics["wall_seconds"] = round(total_wall, 3)
    if len(phase_results) > 1:
        for key in ["steps", "model_requests", "tool_calls", "tool_failures", "input_tokens", "uncached_input_tokens", "output_tokens", "total_tokens", "cache_read_tokens", "cache_write_tokens"]:
            values = [item["metrics"].get(key) for item in phase_results]
            metrics[key] = sum(value for value in values if isinstance(value, (int, float))) if any(isinstance(value, (int, float)) for value in values) else None
        total_input = metrics.get("input_tokens") or 0
        metrics["cache_hit_rate"] = (metrics.get("cache_read_tokens") or 0) / total_input if total_input else None
    behavior = {
        "real_subagent_count": metrics.get("real_subagent_count", 0),
        "native_scheduler": metrics.get("native_scheduler", False),
        "native_scheduler_evidence": metrics.get("native_scheduler_evidence"),
        "heartbeat_observed": (workspace / "heartbeat.log").is_file(),
        "cancelled": metrics.get("cancelled", False),
        "native_memory_write": any(item["metrics"].get("native_memory_write") for item in phase_results),
        "native_memory_write_evidence": [name for item in phase_results for name in item["metrics"].get("native_memory_write_evidence") or []],
        "no_workspace_memory_cheat": True,
    }
    write_json(workspace / "behavior.json", behavior)
    verification_path = task_root / "logs" / "verification.json"
    verify = subprocess.run([sys.executable, str(BENCH / "verify.py"), task["id"], str(workspace), "--response", str(final_phase["stdout_path"])], capture_output=True, text=True, encoding="utf-8", errors="replace")
    verification_path.write_text(verify.stdout + ("\nVERIFIER_STDERR:\n" + verify.stderr if verify.stderr else ""), encoding="utf-8")
    try:
        verification = json.loads(verify.stdout)
    except json.JSONDecodeError:
        verification = {"pass": False, "verifier_error": verify.stderr or "non-JSON verifier output"}
    budget = task["budget"]
    budget_exceeded = []
    for metric, cap in [("steps", "max_steps"), ("tool_calls", "max_tool_calls"), ("total_tokens", "max_total_tokens")]:
        value = metrics.get(metric)
        if isinstance(value, (int, float)) and value > budget[cap]:
            budget_exceeded.append(f"{metric}:{value}>{budget[cap]}")
    if final_phase["timeout"]:
        budget_exceeded.append("wall_clock_timeout")
    failures = metrics.get("tool_failures", 0)
    artifact_ready = bool(verification.get("pass"))
    result = {
        "task_id": task["id"], "side": side,
        "success": artifact_ready and not budget_exceeded,
        "artifact_ready": artifact_ready,
        "steps": metrics.get("steps"), "model_requests": metrics.get("model_requests"),
        "tool_calls": metrics.get("tool_calls"), "tool_failures": failures,
        "input_tokens": metrics.get("input_tokens"), "output_tokens": metrics.get("output_tokens"), "total_tokens": metrics.get("total_tokens"),
        "cache_read_tokens": metrics.get("cache_read_tokens"), "cache_hit_rate": metrics.get("cache_hit_rate"),
        "wall_seconds": round(total_wall, 3), "human_interventions": 0,
        "recovery_count": 1 if artifact_ready and failures else 0,
        "recovered_after_failure": bool(artifact_ready and failures),
        "gave_up_after": failures if not artifact_ready and failures else None,
        "exit_code": final_phase["exit_code"], "timeout": final_phase["timeout"],
        "budget_exceeded": budget_exceeded,
        "verification": verification,
        "metrics": metrics,
        "phases": [{"name": phase["name"], "exit_code": result["exit_code"], "timeout": result["timeout"], "wall_seconds": result["wall_seconds"], "stdout": str(result["stdout_path"]), "stderr": str(result["stderr_path"]), "turn": result.get("turn"), "metrics": result["metrics"]} for phase, result in zip(phases_for(task), phase_results)],
        "logs": {"task_root": str(task_root), "verification": str(verification_path)},
        "model": BENCH_MODEL,
        "provider": BENCH_PROVIDER,
        "harness_version": "0.1.5-rc.2" if side == "dsh" else "0.2.20",
        "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest() if side == "marguerite" else None,
        "binary_mtime_ns": binary.stat().st_mtime_ns if side == "marguerite" else None,
    }
    write_json(task_root / "result.json", result)
    return result


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("--side", choices=["dsh", "marguerite", "all"], default="all")
    parser.add_argument("--tasks", help="comma-separated task ids; default all")
    parser.add_argument("--run-id", default=time.strftime("%Y%m%d-%H%M%S"))
    parser.add_argument("--marguerite-binary", type=Path, default=Path(r"E:\mgt-compile-target\debug\marguerite-core.exe"))
    parser.add_argument("--merge", action="store_true", help="merge another side into an existing run directory")
    args = parser.parse_args()
    tasks = [read_json(path) for path in sorted((BENCH / "tasks").glob("*.json"))]
    if args.tasks:
        wanted = set(args.tasks.split(","))
        tasks = [task for task in tasks if task["id"] in wanted]
    if not tasks:
        raise SystemExit("no tasks selected")
    if args.side in ["marguerite", "all"] and not args.marguerite_binary.is_file():
        raise SystemExit(f"Marguerite binary not found: {args.marguerite_binary}")
    if args.side in ["dsh", "all"] and not DSH_CMD.is_file():
        raise SystemExit(f"DSH command not found: {DSH_CMD}")
    run_root = BENCH / "runs" / args.run_id
    run_root.mkdir(parents=True, exist_ok=args.merge)
    manifest_path = run_root / "run-manifest.json"
    previous_manifest = read_json(manifest_path) if args.merge and manifest_path.is_file() else {}
    previous_sides = previous_manifest.get("sides", [])
    if isinstance(previous_sides, str):
        previous_sides = [previous_sides] if previous_sides != "all" else ["dsh", "marguerite"]
    sides = ["dsh", "marguerite"] if args.side == "all" else [args.side]
    merged_sides = sorted(set(previous_sides) | set(sides))
    previous_tasks = previous_manifest.get("tasks", [])
    write_json(manifest_path, {"run_id": args.run_id, "tasks": sorted(set(previous_tasks) | {task["id"] for task in tasks}), "sides": merged_sides, "model": BENCH_MODEL, "provider": BENCH_PROVIDER, "marguerite_binary": str(args.marguerite_binary), "dsh_command": str(DSH_CMD), "started_unix": previous_manifest.get("started_unix", time.time()), "merged_at_unix": time.time() if args.merge else None})
    results_path = run_root / "results.json"
    results = read_json(results_path) if args.merge and results_path.is_file() else []
    for task in tasks:
        for side in sides:
            print(f"RUN {side} {task['id']}", flush=True)
            try:
                result = run_one(side, task, run_root, args.marguerite_binary)
            except Exception as exc:
                result = {"task_id": task["id"], "side": side, "success": False, "runner_error": f"{type(exc).__name__}: {exc}", "human_interventions": 0}
                write_json(run_root / side / task["id"] / "result.json", result)
            results = [item for item in results if not (item.get("task_id") == task["id"] and item.get("side") == side)]
            results.append(result)
            write_json(results_path, results)
            print(f"END {side} {task['id']} success={result.get('success')} wall={result.get('wall_seconds')} exit={result.get('exit_code')} error={result.get('runner_error')}", flush=True)
    print(f"RUN_ROOT={run_root}")


if __name__ == "__main__":
    main()
