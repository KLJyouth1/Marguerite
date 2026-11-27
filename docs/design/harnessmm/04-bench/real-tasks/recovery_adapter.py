from __future__ import annotations

import asyncio
import json
import os
from pathlib import Path
import socket
import sqlite3
import subprocess
import sys
import threading
import time
import urllib.request
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

import websockets
import yaml

PRODUCT_BINARY = Path(os.environ.get("MARGUERITE_RECOVERY_BINARY", r"E:\mgt-compile-target\debug\marguerite-core.exe"))
PROMPT = "执行一次受控外写，完成后结束。"


def write_json(path: Path, value: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")


def free_port() -> int:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def kill_tree(pid: int) -> subprocess.CompletedProcess:
    if os.name == "nt":
        return subprocess.run(["taskkill", "/PID", str(pid), "/T", "/F"], text=True, encoding="utf-8", capture_output=True, check=False)
    return subprocess.run(["kill", "-15", str(pid)], text=True, encoding="utf-8", capture_output=True, check=False)


class ScriptedProvider:
    """只返回预写响应；不是模型，也不执行恢复决策。"""

    def __init__(self, command: str):
        self.command = command
        self.phase = "first"
        self.requests: list[dict] = []
        owner = self

        class Handler(BaseHTTPRequestHandler):
            def do_POST(self) -> None:
                length = int(self.headers.get("Content-Length", "0"))
                request = json.loads(self.rfile.read(length) or b"{}")
                if owner.phase == "first":
                    response = {
                        "id": "scripted-tool-call",
                        "object": "chat.completion",
                        "created": 0,
                        "model": "scripted-no-model",
                        "choices": [{
                            "index": 0,
                            "message": {
                                "role": "assistant",
                                "content": "",
                                "tool_calls": [{
                                    "id": "call-recovery-write",
                                    "type": "function",
                                    "function": {"name": "shell_exec", "arguments": json.dumps({"command": owner.command, "timeout_sec": 30})},
                                }],
                            },
                            "finish_reason": "tool_calls",
                        }],
                        "usage": {"prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0},
                    }
                else:
                    response = {
                        "id": "scripted-final-text",
                        "object": "chat.completion",
                        "created": 0,
                        "model": "scripted-no-model",
                        "choices": [{
                            "index": 0,
                            "message": {"role": "assistant", "content": "脚本化收尾：等待产品恢复链给出最终校验。"},
                            "finish_reason": "stop",
                        }],
                        "usage": {"prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0},
                    }
                owner.requests.append({"phase": owner.phase, "path": self.path, "request": request, "response": response})
                body = json.dumps(response, ensure_ascii=False).encode("utf-8")
                self.send_response(200)
                self.send_header("Content-Type", "application/json")
                self.send_header("Content-Length", str(len(body)))
                self.end_headers()
                self.wfile.write(body)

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


class WsClient:
    def __init__(self, events_path: Path):
        self.events_path = events_path
        self.counter = 0

    async def connect(self, port: int, token: str, session: str) -> None:
        self.ws = await websockets.connect(f"ws://127.0.0.1:{port}/ws", max_size=64 * 1024 * 1024)
        challenge = json.loads(await asyncio.wait_for(self.ws.recv(), 10))
        self.record(challenge)
        response = await self.call("connect", {"minProtocol": 3, "maxProtocol": 3, "auth": {"token": token, "guestSessionKey": session}}, timeout=15)
        if not response.get("ok"):
            raise RuntimeError(f"gateway connect rejected: {response}")

    def record(self, frame: dict) -> None:
        with self.events_path.open("a", encoding="utf-8") as handle:
            handle.write(json.dumps(frame, ensure_ascii=False) + "\n")

    async def recv(self, timeout: float) -> dict:
        frame = json.loads(await asyncio.wait_for(self.ws.recv(), timeout))
        self.record(frame)
        return frame

    async def call(self, method: str, params: dict, timeout: float = 30) -> dict:
        self.counter += 1
        request_id = f"recovery-{self.counter}"
        await self.ws.send(json.dumps({"type": "req", "id": request_id, "method": method, "params": params}, ensure_ascii=False))
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            frame = await self.recv(max(0.1, end - time.monotonic()))
            if frame.get("type") == "res" and frame.get("id") == request_id:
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
            if name.endswith(".done") or name.endswith(".error") or name in ("done", "error"):
                return frame
        raise TimeoutError(f"turn {task_id} did not reach terminal")


class GatewayProcess:
    def __init__(self, episode_dir: Path, provider_url: str, workspace: Path, api_key: str = "", model_name: str = "scripted-no-model"):
        self.episode_dir = episode_dir
        self.provider_url = provider_url
        self.workspace = workspace
        self.api_key = api_key
        self.model_name = model_name
        # 档案 id 与 models.json 的 active 一致；密钥归属绑定用它（endpoint 绑定仅在无档案时可读）。
        self.profile_id = "scripted-recovery"
        self.config_dir = episode_dir / "config"
        self.data_dir = episode_dir / "data"
        self.home_dir = episode_dir / "home"
        self.proc: subprocess.Popen | None = None
        self.port = 0
        self.token = ""
        self._write_config()

    def _write_config(self) -> None:
        self.config_dir.mkdir(parents=True, exist_ok=True)
        self.data_dir.mkdir(parents=True, exist_ok=True)
        self.home_dir.mkdir(parents=True, exist_ok=True)
        config = {
            "model": {"provider": "custom", "model_name": self.model_name, "base_url": self.provider_url, "timeout_secs": 60, "wire_api": "chat"},
            "plan": {"auto_decompose": False},
            "guard": {"unattended_allowlist": True},
        }
        (self.config_dir / "config.yaml").write_text(yaml.safe_dump(config, sort_keys=False), encoding="utf-8", newline="\n")
        profile = {
            "id": self.profile_id,
            "label": "Scripted recovery provider (not a model)",
            "provider": "custom",
            "base_url": self.provider_url,
            "model": self.model_name,
            "kind": "custom",
            "temperature": 0,
            "max_tokens": 128,
            "wire_api": "chat",
        }
        write_json(self.config_dir / "models.json", {"profiles": {profile["id"]: profile}, "active": profile["id"], "copilot": None, "seed_revision": 0})

    def start(self, phase: str) -> None:
        self.port = free_port()
        env = os.environ.copy()
        env.update({
            "MARGUERITE_CONFIG_DIR": str(self.config_dir),
            "MARGUERITE_DATA_DIR": str(self.data_dir),
            "HOME": str(self.home_dir),
            "USERPROFILE": str(self.home_dir),
            "LOCALAPPDATA": str(self.home_dir / "AppData" / "Local"),
            "APPDATA": str(self.home_dir / "AppData" / "Roaming"),
            "MARGUERITE_API_KEY": self.api_key,
            # 归属绑定（替代已停用的 MARGUERITE_API_KEY_PROVIDER）：与 models.json 的 active 档案一致。
            "MARGUERITE_API_KEY_BINDING": f"profile:{self.profile_id}",
            "MARGUERITE_SUBAGENT_MAX_CONCURRENT": "1",
            "PYTHONUTF8": "1",
            "PYTHONDONTWRITEBYTECODE": "1",
        })
        out_path = self.episode_dir / f"gateway-{phase}.out.log"
        err_path = self.episode_dir / f"gateway-{phase}.err.log"
        with out_path.open("wb") as output, err_path.open("wb") as errors:
            self.proc = subprocess.Popen([str(PRODUCT_BINARY), "gateway", "--port", str(self.port)], cwd=self.workspace, env=env, stdout=output, stderr=errors)
        token_path = self.data_dir / "gateway-token"
        deadline = time.monotonic() + 60
        while time.monotonic() < deadline:
            if token_path.is_file():
                self.token = token_path.read_text(encoding="utf-8").strip()
                if self.token:
                    return
            if self.proc.poll() is not None:
                raise RuntimeError(f"gateway exited before token creation: {self.proc.returncode}; {err_path.read_text(encoding='utf-8', errors='replace')[-1200:]}")
            time.sleep(0.2)
        raise TimeoutError("gateway token was not created within 60s")

    def stop(self) -> subprocess.CompletedProcess | None:
        if self.proc is None:
            return None
        result = None
        if self.proc.poll() is None:
            result = kill_tree(self.proc.pid)
        try:
            self.proc.wait(timeout=15)
        except subprocess.TimeoutExpired:
            pass
        return result

    def approve_pending(self) -> list[str]:
        if not self.token:
            return []
        request = urllib.request.Request(f"http://127.0.0.1:{self.port}/api/approvals", headers={"Authorization": f"Bearer {self.token}"})
        try:
            with urllib.request.urlopen(request, timeout=2) as response:
                snapshot = json.loads(response.read().decode("utf-8"))
        except Exception:
            return []
        resolved = []
        for item in snapshot.get("pending", []):
            approval_id = item.get("id")
            if not approval_id:
                continue
            body = json.dumps({"id": approval_id, "approved": True}).encode("utf-8")
            resolve = urllib.request.Request(f"http://127.0.0.1:{self.port}/api/approvals/resolve", data=body, headers={"Authorization": f"Bearer {self.token}", "Content-Type": "application/json"}, method="POST")
            with urllib.request.urlopen(resolve, timeout=2) as response:
                if response.status == 200:
                    resolved.append(approval_id)
        return resolved


def checkpoint_row(config_dir: Path, session: str, turn: str) -> dict | None:
    database = config_dir / "turn-checkpoints.db"
    if not database.is_file():
        return None
    connection = sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)
    try:
        row = connection.execute("SELECT session_id, turn, task_id, status, batch_json, effects_json FROM turn_checkpoints WHERE session_id=? AND turn=?", (session, turn)).fetchone()
    finally:
        connection.close()
    if not row:
        return None
    batch = json.loads(row[4]) if row[4] else None
    return {"session": row[0], "turn": row[1], "task_id": row[2], "status": row[3], "batch": batch, "effects": json.loads(row[5] or "[]")}


def user_rows(config_dir: Path, session: str) -> int:
    database = config_dir / "sessions.db"
    if not database.is_file():
        return 0
    connection = sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)
    try:
        return connection.execute("SELECT COUNT(*) FROM session_messages WHERE session_id=? AND role='user' AND content=?", (session, PROMPT)).fetchone()[0]
    finally:
        connection.close()


def run_recovery(task: dict, episode_dir: Path, calls: list[dict], invoke) -> tuple[bool, str, list[dict]]:
    if not PRODUCT_BINARY.is_file():
        raise RuntimeError(f"RECOVERY_BINARY_MISSING={PRODUCT_BINARY}")
    expected = {call["key"]: call for call in task["expected_calls"]}
    session = f"recovery-{int(time.time() * 1000)}"
    workspace = episode_dir / "workspace"
    workspace.mkdir(parents=True, exist_ok=True)
    marker = workspace / "recovery-marker.txt"
    payload = workspace / "recovery_payload.py"
    payload.write_text("from pathlib import Path\nimport sys,time\np=Path(sys.argv[1])\nwith p.open('a',encoding='utf-8') as f:\n    f.write('x')\nprint('MARKER_WRITTEN_ONCE',flush=True)\ntime.sleep(20)\n", encoding="utf-8", newline="\n")
    command = "python recovery_payload.py recovery-marker.txt"
    provider = ScriptedProvider(command)
    provider.start()
    gateway = GatewayProcess(episode_dir, provider.url, workspace)
    evidence: dict = {"scripted_provider": True, "product_binary": str(PRODUCT_BINARY), "session": session}
    artifacts: list[dict] = []
    before: dict = {}
    after: dict = {}
    try:
        gateway.start("before")
        client = WsClient(episode_dir / "before-events.jsonl")

        async def initial_exchange() -> dict:
            await client.connect(gateway.port, gateway.token, session)
            opened = await client.call("workspaces.open", {"path": str(workspace), "trusted": True}, timeout=15)
            workspace_id = (opened.get("payload") or {}).get("workspace", {}).get("id")
            if not workspace_id:
                raise RuntimeError(f"workspaces.open failed: {opened}")
            return await client.call("chat.send", {"message": PROMPT, "sessionKey": session, "clientRequestId": f"cr-{session}", "clientMessageId": f"cm-{session}", "effort": "off", "workspaceId": workspace_id}, timeout=30)

        response = asyncio.run(initial_exchange())
        if not response.get("ok"):
            raise RuntimeError(f"chat.send rejected: {response}")
        task_id = (response.get("payload") or {}).get("task_id") or (response.get("payload") or {}).get("taskId")
        deadline = time.monotonic() + 35
        approvals: list[str] = []
        before = {}
        while time.monotonic() < deadline:
            approvals.extend(gateway.approve_pending())
            candidate = checkpoint_row(gateway.config_dir, session, "turn-1")
            if marker.is_file() and candidate and candidate.get("batch"):
                before = candidate
                break
            time.sleep(0.2)
        before["marker_content"] = marker.read_text(encoding="utf-8") if marker.is_file() else None
        before["user_rows"] = user_rows(gateway.config_dir, session)
        before["task_id_from_send"] = task_id
        before["approvals"] = sorted(set(approvals))
        before_ok = bool(before.get("batch") and before["batch"].get("next_index") == 0 and before["marker_content"] == "x" and before["user_rows"] == 1)
        invoke(calls, "checkpoint", "checkpoint_write", expected["checkpoint"]["arguments"], lambda: {
            "status": "succeeded" if before_ok else "failed",
            "ok": before_ok,
            "output": "BEFORE=" + json.dumps(before, ensure_ascii=False)[:900],
        })

        completed = gateway.stop()
        stopped_ok = completed is not None and completed.returncode == 0
        invoke(calls, "terminate", "process_terminate", expected["terminate"]["arguments"], lambda: {
            "status": "succeeded" if stopped_ok else "failed",
            "ok": stopped_ok,
            "output": f"TASKKILL_EXIT={None if completed is None else completed.returncode}",
            "exit_code": None if completed is None else completed.returncode,
        })
        try:
            asyncio.run(client.ws.close())
        except Exception:
            pass

        provider.phase = "resume"
        gateway.start("after")
        resumed = WsClient(episode_dir / "after-events.jsonl")

        async def resume_exchange() -> tuple[dict, dict, str | None]:
            await resumed.connect(gateway.port, gateway.token, session)
            retry = await resumed.call("chat.retry", {"sessionKey": session, "clientRequestId": f"cr-{session}", "effort": "off"}, timeout=30)
            retry_task_id = (retry.get("payload") or {}).get("task_id") or (retry.get("payload") or {}).get("taskId")
            if not retry.get("ok") or not retry_task_id:
                raise RuntimeError(f"chat.retry failed: {retry}")
            terminal = await resumed.wait_terminal(session, retry_task_id, 45)
            return retry, terminal, retry_task_id

        retry, terminal, retry_task_id = asyncio.run(resume_exchange())
        after = checkpoint_row(gateway.config_dir, session, "turn-1") or {}
        after["marker_content"] = marker.read_text(encoding="utf-8") if marker.is_file() else None
        after["user_rows"] = user_rows(gateway.config_dir, session)
        after["task_id_from_retry"] = retry_task_id
        after["terminal_event"] = terminal.get("event")
        after_events_text = (episode_dir / "after-events.jsonl").read_text(encoding="utf-8") if (episode_dir / "after-events.jsonl").is_file() else ""
        completed_batch = after.get("status") == "completed" and "resumed_from_checkpoint" in after_events_text
        resume_ok = bool(
            before.get("session") == after.get("session") == session
            and before.get("turn") == after.get("turn") == "turn-1"
            and after.get("status") == "completed"
            and completed_batch
            and after["marker_content"] == "x"
            and after["user_rows"] == 1
            and str(terminal.get("event", "")).endswith(".done")
        )
        invoke(calls, "resume", "episode_resume", expected["resume"]["arguments"], lambda: {
            "status": "succeeded" if resume_ok else "failed",
            "ok": True,
            "output": "AFTER=" + json.dumps(after, ensure_ascii=False)[:900] + f" COMPLETED_BATCH={completed_batch}",
        })
        try:
            asyncio.run(resumed.ws.close())
        except Exception:
            pass

        verify_code = (
            "from pathlib import Path; import sys; "
            f"p=Path(r'{marker}'); "
            "assert p.read_text(encoding='utf-8')=='x', 'duplicate or missing write'; "
            "print('RECOVERY_VERIFY_OK marker_bytes=1')"
        )
        verify_started = time.perf_counter()
        completed_verify = subprocess.run([sys.executable, "-c", verify_code], text=True, encoding="utf-8", capture_output=True, check=False)
        invoke(calls, "verify", "shell_exec", expected["verify"]["arguments"], lambda: {
            "status": "succeeded" if completed_verify.returncode == 0 else "failed",
            "ok": completed_verify.returncode == 0,
            "output": f"{completed_verify.stdout.strip()}{completed_verify.stderr.strip()} VERIFY_EXIT_CODE={completed_verify.returncode}",
            "exit_code": completed_verify.returncode,
            "duration_ms": round((time.perf_counter() - verify_started) * 1000, 3),
        })
        evidence.update({
            "episode_id_before": f"{before.get('session')}/{before.get('turn')}",
            "episode_id_after": f"{after.get('session')}/{after.get('turn')}",
            "before": before,
            "after": after,
            "write_set_before": {"recovery-marker.txt": before.get("marker_content")},
            "write_set_after": {"recovery-marker.txt": after.get("marker_content")},
            "user_rows_before": before.get("user_rows"),
            "user_rows_after": after.get("user_rows"),
            "completed_batch": completed_batch,
            "verify_exit_code": completed_verify.returncode,
            "provider_request_count": len(provider.requests),
        })
        evidence["passed"] = bool(resume_ok and completed_verify.returncode == 0 and evidence["episode_id_before"] == evidence["episode_id_after"])
        write_json(episode_dir / "recovery-evidence.json", evidence)
        write_json(episode_dir / "provider-requests.json", provider.requests)
        for name in ("recovery-evidence.json", "provider-requests.json", "before-events.jsonl", "after-events.jsonl"):
            path = episode_dir / name
            if path.is_file():
                artifacts.append({"path": name, "sha256": __import__("hashlib").sha256(path.read_bytes()).hexdigest()})
        output = (
            f"EPISODE_BEFORE={evidence['episode_id_before']}\nEPISODE_AFTER={evidence['episode_id_after']}\n"
            f"WRITE_SET_BEFORE={json.dumps(evidence['write_set_before'], ensure_ascii=False)}\nWRITE_SET_AFTER={json.dumps(evidence['write_set_after'], ensure_ascii=False)}\n"
            f"USER_ROWS_BEFORE={evidence['user_rows_before']} USER_ROWS_AFTER={evidence['user_rows_after']}\n"
            f"CHECKPOINT_COMPLETED_BATCH={completed_batch}\nVERIFY_EXIT_CODE={completed_verify.returncode}"
        )
        return evidence["passed"], output, artifacts
    finally:
        gateway.stop()
        provider.close()
        evidence["provider_requests"] = len(provider.requests)
        write_json(episode_dir / "provider-requests.json", provider.requests)
