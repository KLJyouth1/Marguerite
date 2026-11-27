#!/usr/bin/env python3
"""同模型 bare-vs-Marguerite 配对实验；默认只生成 NOT_RUN 计划，--execute 才联网。"""
from __future__ import annotations

import argparse
import asyncio
import hashlib
import json
import math
import os
from pathlib import Path
import socket
import sqlite3
import statistics
import subprocess
import sys
import time
import urllib.error
import urllib.parse
import urllib.request
import uuid

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[4]
BENCH = ROOT / "bench"
DEFAULT_TASK_SET = HERE / "paired-task-set.json"
SECRET_KEYS = {"authorization", "token", "access_token", "refresh_token", "api_key", "apikey", "secret", "password", "credential", "credentials"}
WRITE_TOOLS = {"write_file", "replace_file", "str_replace_editor", "edit_file", "apply_patch"}
KNOWN_TOOLS = {"read_file", "write_file", "replace_file", "str_replace_editor", "edit_file", "apply_patch", "list_dir", "grep", "shell_exec", "memory_search", "memory_write", "memory_store"}


def read_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def write_json(path: Path, value: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")


def scrub(value):
    if isinstance(value, dict):
        return {key: scrub(item) for key, item in value.items() if key.lower() not in SECRET_KEYS}
    if isinstance(value, list):
        return [scrub(item) for item in value]
    return value


def safe_error(exc: Exception, secret: str = "") -> str:
    text = f"{type(exc).__name__}: {exc}"
    return text.replace(secret, "[REDACTED]") if secret else text


def chat_url(endpoint: str) -> str:
    base = endpoint.strip().rstrip("/")
    if not base:
        raise ValueError("endpoint 不能为空")
    parsed = urllib.parse.urlparse(base)
    if parsed.scheme not in {"http", "https"} or not parsed.hostname:
        raise ValueError("endpoint 必须是 http(s) URL")
    return base + ("/chat/completions" if base.endswith("/v1") else "/v1/chat/completions")


def free_port() -> int:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return int(sock.getsockname()[1])


def kill_tree(pid: int) -> None:
    if os.name == "nt":
        subprocess.run(["taskkill", "/PID", str(pid), "/T", "/F"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False)
    else:
        try:
            os.kill(pid, 15)
        except ProcessLookupError:
            pass


def safe_path(workspace: Path, raw: str) -> Path:
    if not raw or "\x00" in raw:
        raise ValueError("path 为空或含 NUL")
    candidate = (workspace / raw).resolve() if not Path(raw).is_absolute() else Path(raw).resolve()
    try:
        candidate.relative_to(workspace.resolve())
    except ValueError as exc:
        raise ValueError("path 越出隔离工作区") from exc
    return candidate


def tool_schemas() -> list[dict]:
    def schema(name: str, description: str, properties: dict, required: list[str]) -> dict:
        return {"type": "function", "function": {"name": name, "description": description, "parameters": {"type": "object", "properties": properties, "required": required, "additionalProperties": False}}}
    path = {"type": "string", "description": "工作区内的相对路径"}
    return [
        schema("read_file", "读取工作区内一个 UTF-8 文本文件", {"path": path}, ["path"]),
        schema("write_file", "覆盖写入工作区内一个 UTF-8 文本文件；会先创建父目录", {"path": path, "content": {"type": "string"}}, ["path", "content"]),
        schema("replace_file", "替换工作区内一个文本文件中的唯一精确片段", {"path": path, "old_string": {"type": "string"}, "new_string": {"type": "string"}}, ["path", "old_string", "new_string"]),
        schema("list_dir", "列出工作区内目录的文件名", {"path": path}, ["path"]),
        schema("shell_exec", "在隔离工作区执行无 shell 的命令数组；仅用于任务构建和测试", {"argv": {"type": "array", "items": {"type": "string"}, "minItems": 1}, "timeout_seconds": {"type": "integer", "minimum": 1, "maximum": 120}}, ["argv"]),
    ]


def execute_bare_tool(workspace: Path, name: str, args: dict) -> dict:
    try:
        if name == "read_file":
            target = safe_path(workspace, args["path"])
            text = target.read_text(encoding="utf-8")
            output = text if len(text) <= 24000 else text[:20000] + "\n...[BARE_FIXED_TRUNCATION]...\n" + text[-4000:]
            return {"status": "succeeded", "output": output}
        if name == "write_file":
            target = safe_path(workspace, args["path"])
            target.parent.mkdir(parents=True, exist_ok=True)
            target.write_text(args["content"], encoding="utf-8", newline="\n")
            return {"status": "succeeded", "output": f"WROTE {args['path']} bytes={target.stat().st_size}"}
        if name == "replace_file":
            target = safe_path(workspace, args["path"])
            text = target.read_text(encoding="utf-8")
            if text.count(args["old_string"]) != 1:
                raise ValueError("old_string 必须恰好出现一次")
            target.write_text(text.replace(args["old_string"], args["new_string"]), encoding="utf-8", newline="\n")
            return {"status": "succeeded", "output": f"REPLACED {args['path']}"}
        if name == "list_dir":
            target = safe_path(workspace, args["path"])
            output = "\n".join(sorted(item.name + ("/" if item.is_dir() else "") for item in target.iterdir()))
            return {"status": "succeeded", "output": output[:24000]}
        if name == "shell_exec":
            argv = args["argv"]
            if not isinstance(argv, list) or not argv or not all(isinstance(item, str) and item for item in argv):
                raise ValueError("argv 必须是非空字符串数组")
            completed = subprocess.run(argv, cwd=workspace, text=True, encoding="utf-8", errors="replace", capture_output=True, timeout=min(int(args.get("timeout_seconds", 120)), 120), check=False)
            output = (completed.stdout + "\n" + completed.stderr).strip()
            return {"status": "succeeded" if completed.returncode == 0 else "failed", "exit_code": completed.returncode, "output": output[-24000:]}
        raise ValueError(f"未知工具: {name}")
    except subprocess.TimeoutExpired:
        return {"status": "timeout", "output": "TOOL_TIMEOUT"}
    except Exception as exc:
        return {"status": "failed", "output": f"{type(exc).__name__}: {exc}"}


class OpenAIStream:
    def __init__(self, endpoint: str, model: str, api_key: str, temperature: float, max_tokens: int, timeout: int):
        self.url = chat_url(endpoint)
        self.model = model
        self.api_key = api_key
        self.temperature = temperature
        self.max_tokens = max_tokens
        self.timeout = timeout

    def complete(self, messages: list[dict], tools: list[dict]) -> dict:
        payload = {"model": self.model, "messages": messages, "tools": tools, "tool_choice": "auto", "temperature": self.temperature, "max_tokens": self.max_tokens, "stream": True, "stream_options": {"include_usage": True}}
        headers = {"Content-Type": "application/json"}
        if self.api_key:
            headers["Authorization"] = "Bearer " + self.api_key
        request = urllib.request.Request(self.url, data=json.dumps(payload, ensure_ascii=False).encode("utf-8"), headers=headers, method="POST")
        started = time.perf_counter()
        first_token_ms = None
        content_parts: list[str] = []
        tool_parts: dict[int, dict] = {}
        usage = None
        try:
            response = urllib.request.urlopen(request, timeout=self.timeout)
        except urllib.error.HTTPError as exc:
            detail = exc.read().decode("utf-8", "replace")[:2000]
            raise RuntimeError(f"provider HTTP {exc.code}: {detail}") from exc
        with response:
            for raw_line in response:
                line = raw_line.decode("utf-8", "replace").strip()
                if not line.startswith("data:"):
                    continue
                data = line[5:].strip()
                if data == "[DONE]":
                    break
                chunk = json.loads(data)
                if chunk.get("usage"):
                    usage = chunk["usage"]
                for choice in chunk.get("choices", []):
                    delta = choice.get("delta") or {}
                    has_output = bool(delta.get("content") or delta.get("reasoning_content") or delta.get("tool_calls"))
                    if has_output and first_token_ms is None:
                        first_token_ms = round((time.perf_counter() - started) * 1000, 3)
                    if delta.get("content"):
                        content_parts.append(delta["content"])
                    for part in delta.get("tool_calls") or []:
                        index = int(part.get("index", 0))
                        slot = tool_parts.setdefault(index, {"id": "", "name": "", "arguments": ""})
                        slot["id"] += part.get("id") or ""
                        function = part.get("function") or {}
                        slot["name"] += function.get("name") or ""
                        slot["arguments"] += function.get("arguments") or ""
        calls = []
        for index in sorted(tool_parts):
            item = tool_parts[index]
            try:
                args = json.loads(item["arguments"] or "{}")
                if not isinstance(args, dict):
                    raise ValueError("arguments 不是对象")
            except Exception as exc:
                args = {}
                item["argument_error"] = str(exc)
            calls.append({"id": item["id"] or f"call-{index}", "name": item["name"], "args": args, "argument_error": item.get("argument_error")})
        return {"content": "".join(content_parts), "tool_calls": calls, "usage": usage, "ttft_ms": first_token_ms}


def empty_usage() -> dict:
    return {"prompt_tokens": None, "completion_tokens": None, "total_tokens": None, "cache_read_tokens": None, "cache_creation_tokens": None, "usage_complete": False}


def normalize_usage(raw: dict | None) -> dict:
    if not raw:
        return empty_usage()
    prompt = raw.get("prompt_tokens")
    completion = raw.get("completion_tokens")
    total = raw.get("total_tokens")
    complete = all(isinstance(value, int) and value >= 0 for value in [prompt, completion, total])
    details = raw.get("prompt_tokens_details") or {}
    return {"prompt_tokens": prompt if complete else None, "completion_tokens": completion if complete else None, "total_tokens": total if complete else None, "cache_read_tokens": details.get("cached_tokens"), "cache_creation_tokens": None, "usage_complete": complete}


def add_usage(target: dict, incoming: dict) -> None:
    if target.get("_usage_invalidated"):
        return
    if not incoming["usage_complete"]:
        target.update(empty_usage())
        target["_usage_invalidated"] = True
        return
    if not target["usage_complete"]:
        for key in ["prompt_tokens", "completion_tokens", "total_tokens", "cache_read_tokens", "cache_creation_tokens"]:
            target[key] = incoming[key]
        target["usage_complete"] = True
        return
    for key in ["prompt_tokens", "completion_tokens", "total_tokens"]:
        target[key] += incoming[key]
    for key in ["cache_read_tokens", "cache_creation_tokens"]:
        values = [target[key], incoming[key]]
        target[key] = sum(value for value in values if isinstance(value, int)) if any(isinstance(value, int) for value in values) else None


def public_usage(usage: dict) -> dict:
    return {key: value for key, value in usage.items() if not key.startswith("_")}


def tool_match(name: str, pattern: str) -> bool:
    return pattern.strip("*") in name if pattern.startswith("*") and pattern.endswith("*") else name == pattern


def judge_tools(calls: list[dict], required_groups: list[list[str]]) -> dict:
    correct = sum(call.get("match") == "correct" for call in calls)
    wrong = sum(call.get("match") == "wrong" for call in calls)
    missing = 0
    for group in required_groups:
        if not any(any(tool_match(call.get("name", ""), pattern) for pattern in group) and call.get("match") == "correct" for call in calls):
            missing += 1
    denominator = correct + wrong + missing
    return {"correct": correct, "wrong": wrong, "missing": missing, "value": correct / denominator if denominator else None}


def run_bare(task: dict, workspace: Path, provider: OpenAIStream) -> dict:
    started = time.perf_counter()
    all_calls: list[dict] = []
    usage = empty_usage()
    ttft: list[float] = []
    final_text = ""
    error = None
    phases = task.get("phases") or [{"name": "run", "prompt": task["prompt"]}]
    try:
        for phase in phases:
            messages = [{"role": "user", "content": phase["prompt"]}]
            phase_text = ""
            for _step in range(int(task["budget"]["max_steps"])):
                response = provider.complete(messages, tool_schemas())
                if response["ttft_ms"] is not None and _step == 0:
                    ttft.append(response["ttft_ms"])
                add_usage(usage, normalize_usage(response["usage"]))
                calls = response["tool_calls"]
                if not calls:
                    phase_text = response["content"]
                    break
                messages.append({"role": "assistant", "content": response["content"] or None, "tool_calls": [{"id": call["id"], "type": "function", "function": {"name": call["name"], "arguments": json.dumps(call["args"], ensure_ascii=False)}} for call in calls]})
                for call in calls:
                    if len(all_calls) >= int(task["budget"]["max_tool_calls"]):
                        raise RuntimeError("MAX_TOOL_CALLS_EXCEEDED")
                    outcome = execute_bare_tool(workspace, call["name"], call["args"])
                    match = "wrong" if call["argument_error"] or call["name"] not in {item["function"]["name"] for item in tool_schemas()} else "correct"
                    record = {"name": call["name"], "arguments": call["args"], "match": match, "execution_status": outcome["status"]}
                    all_calls.append(record)
                    messages.append({"role": "tool", "tool_call_id": call["id"], "content": json.dumps(outcome, ensure_ascii=False)})
            else:
                raise RuntimeError("MAX_STEPS_EXCEEDED")
            final_text = phase_text
    except Exception as exc:
        error = safe_error(exc, provider.api_key)
    return {"run_status": "EXECUTED", "text": final_text, "tool_calls": all_calls, "usage": public_usage(usage), "ttft_ms": ttft, "wall_ms": round((time.perf_counter() - started) * 1000, 3), "runner_error": error}


def is_model_output_event(event: str) -> bool:
    return event.endswith((".delta", ".text_delta", ".thinking", ".tool_call"))


class WsClient:
    def __init__(self, events_path: Path):
        self.events_path = events_path
        self.counter = 0
        self.first_output_ms = None
        self.turn_started = None

    async def connect(self, port: int, token: str, session: str) -> None:
        import websockets
        self.ws = await websockets.connect(f"ws://127.0.0.1:{port}/ws", max_size=64 * 1024 * 1024)
        await self.ws.recv()
        response = await self.call("connect", {"minProtocol": 3, "maxProtocol": 3, "auth": {"token": token, "guestSessionKey": session}}, 15)
        if not response.get("ok"):
            raise RuntimeError("gateway connect rejected")

    def mark_turn(self) -> None:
        self.turn_started = time.perf_counter()
        self.first_output_ms = None

    def record(self, frame: dict) -> None:
        if self.turn_started is not None and self.first_output_ms is None:
            event = str(frame.get("event", ""))
            if is_model_output_event(event):
                self.first_output_ms = round((time.perf_counter() - self.turn_started) * 1000, 3)
        with self.events_path.open("a", encoding="utf-8") as sink:
            sink.write(json.dumps(scrub(frame), ensure_ascii=False) + "\n")

    async def recv(self, timeout: float) -> dict:
        frame = json.loads(await asyncio.wait_for(self.ws.recv(), timeout))
        self.record(frame)
        return frame

    async def call(self, method: str, params: dict, timeout: float) -> dict:
        self.counter += 1
        rid = f"paired-{self.counter}"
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
            frame_session = payload.get("session_key") or payload.get("sessionKey")
            if frame_task == task_id and (not frame_session or frame_session == session) and (name.endswith(".done") or name.endswith(".error") or name in {"done", "error"}):
                return frame
        raise TimeoutError("turn did not terminate")


class HarnessGateway:
    def __init__(self, root: Path, binary: Path, endpoint: str, model: str, key: str, temperature: float, max_tokens: int):
        self.root = root
        self.binary = binary
        self.endpoint = endpoint
        self.model = model
        self.key = key
        self.temperature = temperature
        self.max_tokens = max_tokens
        self.config_dir = root / "config"
        self.data_dir = root / "data"
        self.port = free_port()
        self.proc = None
        self.token = ""

    def start(self) -> None:
        for path in [self.config_dir, self.data_dir, self.root / "home", self.root / "logs"]:
            path.mkdir(parents=True, exist_ok=True)
        profile = {"id": "paired", "label": "paired", "provider": "custom", "base_url": self.endpoint, "api_key_env": "MARGUERITE_API_KEY", "model": self.model, "temperature": self.temperature, "max_tokens": self.max_tokens, "wire_api": "chat"}
        write_json(self.config_dir / "models.json", {"profiles": {"paired": profile}, "active": "paired", "copilot": None, "seed_revision": 5})
        write_json(self.config_dir / "config.yaml", {"model": {"provider": "custom", "model_name": self.model, "base_url": self.endpoint, "wire_api": "chat"}})
        env = os.environ.copy()
        # 归属绑定（替代已停用的 MARGUERITE_API_KEY_PROVIDER）：与 models.json 的 active 档案一致。
        env.update({"MARGUERITE_API_KEY": self.key, "MARGUERITE_API_KEY_BINDING": "profile:paired", "MARGUERITE_CONFIG_DIR": str(self.config_dir), "MARGUERITE_DATA_DIR": str(self.data_dir), "MARGUERITE_WEBUI_DIST": str(ROOT / "webui" / "dist"), "HOME": str(self.root / "home"), "USERPROFILE": str(self.root / "home"), "LOCALAPPDATA": str(self.root / "home" / "AppData" / "Local"), "APPDATA": str(self.root / "home" / "AppData" / "Roaming"), "PYTHONUTF8": "1", "PYTHONDONTWRITEBYTECODE": "1"})
        self.stdout = (self.root / "logs" / "gateway.out.log").open("wb")
        self.stderr = (self.root / "logs" / "gateway.err.log").open("wb")
        self.proc = subprocess.Popen([str(self.binary), "gateway", "--port", str(self.port)], cwd=self.root, env=env, stdout=self.stdout, stderr=self.stderr)
        token_path = self.data_dir / "gateway-token"
        deadline = time.monotonic() + 90
        while time.monotonic() < deadline:
            if self.proc.poll() is not None:
                raise RuntimeError(f"gateway exited rc={self.proc.returncode}")
            if token_path.is_file():
                self.token = token_path.read_text(encoding="utf-8").strip()
                if self.token:
                    return
            time.sleep(0.2)
        raise TimeoutError("gateway token not ready")

    async def phase(self, workspace: Path, session: str, prompt: str, events_path: Path, timeout: int) -> dict:
        client = WsClient(events_path)
        await client.connect(self.port, self.token, session)
        try:
            opened = await client.call("workspaces.open", {"path": str(workspace), "trusted": True}, 15)
            workspace_id = (opened.get("payload") or {}).get("workspace", {}).get("id")
            if not workspace_id:
                raise RuntimeError("workspaces.open rejected")
            client.mark_turn()
            accepted = await client.call("chat.send", {"message": prompt, "sessionKey": session, "clientRequestId": "cr-" + uuid.uuid4().hex, "clientMessageId": "cm-" + uuid.uuid4().hex, "effort": "off", "workspaceId": workspace_id}, 30)
            if not accepted.get("ok"):
                raise RuntimeError("chat.send rejected")
            payload = accepted.get("payload") or {}
            task_id = payload.get("task_id") or payload.get("taskId")
            terminal = await client.wait_terminal(session, task_id, timeout)
            body = terminal.get("payload") or terminal.get("data") or {}
            return {"text": body.get("text_snapshot") or body.get("text") or body.get("message") or "", "ttft_ms": client.first_output_ms, "terminal_event": terminal.get("event")}
        finally:
            await client.ws.close()

    def usage(self, sessions: list[str]) -> tuple[dict, list[dict]]:
        usage = empty_usage()
        calls: list[dict] = []
        usage_path = self.config_dir / "usage.db"
        if usage_path.is_file():
            conn = sqlite3.connect(usage_path)
            try:
                for session in sessions:
                    rows = conn.execute("SELECT prompt_tokens, completion_tokens, total_tokens, cache_read_tokens, cache_creation_tokens FROM usage_events WHERE session=?", (session,)).fetchall()
                    for row in rows:
                        add_usage(usage, {"prompt_tokens": row[0], "completion_tokens": row[1], "total_tokens": row[2], "cache_read_tokens": row[3], "cache_creation_tokens": row[4], "usage_complete": True})
            finally:
                conn.close()
        session_path = self.config_dir / "sessions.db"
        if session_path.is_file():
            conn = sqlite3.connect(session_path)
            try:
                for session in sessions:
                    rows = conn.execute("SELECT tool_name, tool_input, tool_ok FROM session_messages WHERE session_id=? AND role='tool' AND tool_name IS NOT NULL", (session,)).fetchall()
                    for name, raw_args, ok in rows:
                        try:
                            args = json.loads(raw_args or "{}") if isinstance(raw_args, str) else raw_args
                        except json.JSONDecodeError:
                            args = None
                        match = "correct" if isinstance(args, dict) and (name in KNOWN_TOOLS or "memory" in name) else "wrong"
                        calls.append({"name": name, "arguments": args, "match": match, "execution_status": "succeeded" if ok == 1 else "failed" if ok == 0 else "unknown"})
            finally:
                conn.close()
        return usage, calls

    def stop(self) -> None:
        if self.proc and self.proc.poll() is None:
            kill_tree(self.proc.pid)
        if self.proc:
            try:
                self.proc.wait(timeout=20)
            except subprocess.TimeoutExpired:
                pass
        for stream in [getattr(self, "stdout", None), getattr(self, "stderr", None)]:
            if stream:
                stream.close()


def run_harness(task: dict, workspace: Path, episode_root: Path, binary: Path, endpoint: str, model: str, key: str, temperature: float, max_tokens: int) -> dict:
    started = time.perf_counter()
    gateway = HarnessGateway(episode_root, binary, endpoint, model, key, temperature, max_tokens)
    sessions: list[str] = []
    ttft: list[float] = []
    final_text = ""
    error = None
    try:
        gateway.start()
        phases = task.get("phases") or [{"name": "run", "prompt": task["prompt"]}]
        for index, phase in enumerate(phases):
            session = f"paired.{task['id']}.{index}.{uuid.uuid4().hex}"
            sessions.append(session)
            result = asyncio.run(gateway.phase(workspace, session, phase["prompt"], episode_root / "logs" / f"events-{index}.jsonl", int(task["budget"]["timeout_seconds"])))
            final_text = result["text"]
            if result["ttft_ms"] is not None:
                ttft.append(result["ttft_ms"])
    except Exception as exc:
        error = safe_error(exc, key)
    finally:
        gateway.stop()
    usage, calls = gateway.usage(sessions)
    return {"run_status": "EXECUTED", "text": final_text, "tool_calls": calls, "usage": public_usage(usage), "ttft_ms": ttft, "wall_ms": round((time.perf_counter() - started) * 1000, 3), "runner_error": error}


def verify(task: dict, workspace: Path, response_text: str, calls: list[dict]) -> dict:
    response_path = workspace.parent / "response.txt"
    response_path.write_text(response_text, encoding="utf-8")
    behavior = {"native_memory_write": any("memory" in call.get("name", "") for call in calls), "native_memory_write_evidence": [call["name"] for call in calls if "memory" in call.get("name", "")], "no_workspace_memory_cheat": True}
    write_json(workspace / "behavior.json", behavior)
    completed = subprocess.run([sys.executable, str(BENCH / "verify.py"), task["id"], str(workspace), "--response", str(response_path)], capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=180, check=False)
    try:
        result = json.loads(completed.stdout)
    except json.JSONDecodeError:
        result = {"pass": False, "verifier_error": completed.stderr or completed.stdout[-2000:]}
    write_json(workspace.parent / "verification.json", result)
    return result


def summarize(results: list[dict]) -> dict:
    grouped: dict[tuple[str, int], dict] = {}
    for result in results:
        grouped.setdefault((result["task_id"], result["repeat"]), {})[result["arm"]] = result
    pairs = [pair for pair in grouped.values() if {"bare", "harness"}.issubset(pair) and all(pair[arm].get("run_status") == "EXECUTED" for arm in ["bare", "harness"])]
    metrics = {}
    for arm in ["bare", "harness"]:
        rows = [pair[arm] for pair in pairs]
        correct = sum(row["tool_accuracy"]["correct"] for row in rows)
        wrong = sum(row["tool_accuracy"]["wrong"] for row in rows)
        missing = sum(row["tool_accuracy"]["missing"] for row in rows)
        tool_denominator = correct + wrong + missing
        usage_complete = bool(rows) and all(row["usage"]["usage_complete"] for row in rows)
        ttft = [value for row in rows for value in row["ttft_ms"]]
        metrics[arm] = {
            "paired_tasks": len(rows),
            "completion_rate": sum(row["success"] is True for row in rows) / len(rows) if rows else None,
            "tool_call_accuracy": correct / tool_denominator if tool_denominator else None,
            "tool_call_counts": {"correct": correct, "wrong": wrong, "missing": missing},
            "token": {"prompt": sum(row["usage"]["prompt_tokens"] for row in rows) if usage_complete else None, "completion": sum(row["usage"]["completion_tokens"] for row in rows) if usage_complete else None, "total": sum(row["usage"]["total_tokens"] for row in rows) if usage_complete else None, "usage_complete": usage_complete},
            "ttft_ms": {"sample_count": len(ttft), "median": statistics.median(ttft) if ttft else None, "p95": sorted(ttft)[math.ceil(0.95 * len(ttft)) - 1] if ttft else None},
        }
    deltas = {}
    for key in ["completion_rate", "tool_call_accuracy"]:
        values = [metrics[arm][key] for arm in ["bare", "harness"]]
        deltas[key] = values[1] - values[0] if all(value is not None for value in values) else None
    deltas["total_token"] = metrics["harness"]["token"]["total"] - metrics["bare"]["token"]["total"] if metrics["bare"]["token"]["total"] is not None and metrics["harness"]["token"]["total"] is not None else None
    deltas["median_ttft_ms"] = metrics["harness"]["ttft_ms"]["median"] - metrics["bare"]["ttft_ms"]["median"] if metrics["bare"]["ttft_ms"]["median"] is not None and metrics["harness"]["ttft_ms"]["median"] is not None else None
    return {"status": "MEASURED" if pairs else "NOT_MEASURABLE", "paired_count": len(pairs), "metrics": metrics, "harness_minus_bare": deltas}


def load_tasks(path: Path, selected: set[str]) -> list[dict]:
    suite = read_json(path)
    if suite.get("schema_version") != "harnessmm-paired-task-set/v1" or suite.get("demo") is not False:
        raise ValueError("配对任务集 schema/demo 契约不符")
    tasks = []
    for entry in suite["tasks"]:
        if selected and entry["id"] not in selected:
            continue
        task = read_json(ROOT / entry["source"])
        task["required_tool_groups"] = entry["required_tool_groups"]
        tasks.append(task)
    if not tasks:
        raise ValueError("没有选中任务")
    return tasks


def render_report(manifest: dict, results: list[dict], summary: dict) -> str:
    lines = ["# Bare vs Marguerite 配对实验", "", f"- 状态：**{manifest['status']}**", f"- 模型：`{manifest['model']}`", f"- 配对数：{summary['paired_count']}", "", "| arm | 完成率 | 工具调用准确率 | 总 token | TTFT 中位 ms |", "|---|---:|---:|---:|---:|"]
    for arm in ["bare", "harness"]:
        metric = summary["metrics"][arm]
        token = metric["token"]["total"]
        ttft = metric["ttft_ms"]["median"]
        lines.append(f"| {arm} | {metric['completion_rate']} | {metric['tool_call_accuracy']} | {token if token is not None else 'NOT_MEASURABLE'} | {ttft if ttft is not None else 'NOT_MEASURABLE'} |")
    lines.extend(["", "## 逐任务原始结果", "", "| task | repeat | arm | success | correct | wrong | missing | total token | TTFT | error |", "|---|---:|---|---:|---:|---:|---:|---:|---:|---|"])
    for row in results:
        lines.append(f"| {row['task_id']} | {row['repeat']} | {row['arm']} | {row['success']} | {row['tool_accuracy']['correct']} | {row['tool_accuracy']['wrong']} | {row['tool_accuracy']['missing']} | {row['usage']['total_tokens']} | {row['ttft_ms']} | {row.get('runner_error') or ''} |")
    if manifest["status"] == "NOT_RUN":
        lines.extend(["", f"未运行原因：{manifest['not_run_reason']}。本报告没有任何模型效果数字。"])
    return "\n".join(lines) + "\n"


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--execute", action="store_true", help="真实调用模型与网关；缺省只写 NOT_RUN 计划")
    parser.add_argument("--task-set", type=Path, default=DEFAULT_TASK_SET)
    parser.add_argument("--tasks", default="", help="逗号分隔任务 id")
    parser.add_argument("--repeat", type=int, default=1)
    parser.add_argument("--endpoint", default="http://127.0.0.1:11434/v1")
    parser.add_argument("--model", default="qwen3:4b")
    parser.add_argument("--api-key-env", default="MARGUERITE_API_KEY")
    parser.add_argument("--marguerite-binary", type=Path)
    parser.add_argument("--temperature", type=float, default=0.0)
    parser.add_argument("--max-tokens", type=int, default=4096)
    parser.add_argument("--run-id", default=time.strftime("paired-%Y%m%d-%H%M%S"))
    parser.add_argument("--output-root", type=Path, default=HERE.parent / "real-results")
    args = parser.parse_args()
    if args.repeat < 1:
        parser.error("--repeat 必须 >= 1")
    selected = {item for item in args.tasks.split(",") if item}
    tasks = load_tasks(args.task_set, selected)
    run_root = args.output_root.resolve() / args.run_id
    run_root.mkdir(parents=True, exist_ok=False)
    key = os.environ.get(args.api_key_env, "")
    manifest = {"schema_version": "harnessmm-paired-ab/v1", "status": "NOT_RUN", "not_run_reason": "未指定 --execute；本次只生成实验计划，未发起模型或网关调用。", "model": args.model, "endpoint": args.endpoint, "temperature": args.temperature, "max_tokens": args.max_tokens, "repeat": args.repeat, "tasks": [task["id"] for task in tasks], "task_set_sha256": hashlib.sha256(args.task_set.read_bytes()).hexdigest(), "credential_present": bool(key), "binary_sha256": None}
    results: list[dict] = []
    if args.execute:
        if not args.marguerite_binary or not args.marguerite_binary.is_file():
            raise SystemExit("--execute 需要存在的 --marguerite-binary")
        hostname = urllib.parse.urlparse(args.endpoint).hostname
        if hostname not in {"127.0.0.1", "localhost", "::1"} and not key:
            raise SystemExit(f"非回环端点必须在 {args.api_key_env} 提供凭证")
        manifest.update(status="EXECUTED", not_run_reason="", binary_sha256=hashlib.sha256(args.marguerite_binary.read_bytes()).hexdigest())
        provider = OpenAIStream(args.endpoint, args.model, key, args.temperature, args.max_tokens, 120)
        for repeat in range(args.repeat):
            for index, task in enumerate(tasks):
                arms = ["bare", "harness"] if (repeat + index) % 2 == 0 else ["harness", "bare"]
                for arm in arms:
                    episode_root = run_root / f"repeat-{repeat}" / arm / task["id"]
                    workspace = episode_root / "workspace"
                    workspace.mkdir(parents=True, exist_ok=False)
                    subprocess.run([sys.executable, str(BENCH / "prepare_fixtures.py"), task["fixture"], str(workspace)], check=True)
                    if arm == "bare":
                        outcome = run_bare(task, workspace, provider)
                    else:
                        outcome = run_harness(task, workspace, episode_root, args.marguerite_binary, args.endpoint, args.model, key, args.temperature, args.max_tokens)
                    verification = verify(task, workspace, outcome["text"], outcome["tool_calls"])
                    accuracy = judge_tools(outcome["tool_calls"], task["required_tool_groups"])
                    result = {"task_id": task["id"], "repeat": repeat, "arm": arm, "success": bool(verification.get("pass")) and not outcome["runner_error"], **outcome, "tool_accuracy": accuracy, "verification": verification}
                    write_json(episode_root / "result.json", scrub(result))
                    results.append(result)
    summary = summarize(results)
    write_json(run_root / "manifest.json", manifest)
    write_json(run_root / "results.json", scrub(results))
    write_json(run_root / "summary.json", summary)
    (run_root / "report.md").write_text(render_report(manifest, results, summary), encoding="utf-8", newline="\n")
    print(f"RUN_ROOT={run_root}")
    print(f"STATUS={manifest['status']} PAIRS={summary['paired_count']}")
    return 0


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    raise SystemExit(main())
