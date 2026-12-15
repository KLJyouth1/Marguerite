from __future__ import annotations

import asyncio
import hashlib
import json
import os
from pathlib import Path
import re
import sqlite3
import subprocess
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

from recovery_adapter import GatewayProcess, WsClient

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[4]
FAKE_KEY = "sk-marguerite-live-adapter-fake-not-a-secret"
LIVE_TASKS = ("PY-REPAIR-001", "JSON-REPAIR-002", "VUE-TYPE-005", "CONTEXT-MISSING-012B", "BASELINE-REPORT-006")


class AdapterError(RuntimeError):
    pass


def write_json(path: Path, value: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def nonstream_response(content: str, usage: dict, tool_call: dict | None = None) -> dict:
    message = {"role": "assistant", "content": content}
    if tool_call:
        message["tool_calls"] = [tool_call]
    return {
        "id": "fake-live-adapter",
        "object": "chat.completion",
        "created": int(time.time()),
        "model": "scripted-no-model",
        "choices": [{"index": 0, "message": message, "finish_reason": "tool_calls" if tool_call else "stop"}],
        "usage": usage,
    }


class ScenarioProvider:
    def __init__(self, task_id: str, fixtures: dict, scenario: str, baseline_context: dict | None):
        self.task_id = task_id
        self.fixtures = fixtures
        self.scenario = scenario
        self.baseline_context = baseline_context or {}
        self.requests: list[dict] = []
        owner = self

        class Handler(BaseHTTPRequestHandler):
            def do_POST(self) -> None:
                started = time.perf_counter()
                length = int(self.headers.get("Content-Length", "0"))
                payload = json.loads(self.rfile.read(length) or b"{}")
                stream_requested = payload.get("stream") is True
                messages = payload.get("messages") or []
                tool_results = [{"role": item.get("role"), "name": item.get("name"), "content": item.get("content")} for item in messages if item.get("role") == "tool"]
                tool_count = len(tool_results)
                usage_index = len(owner.requests) + 1
                usage = {"prompt_tokens": 100 + usage_index * 10, "completion_tokens": 20 + usage_index, "total_tokens": 120 + usage_index * 11}
                if not stream_requested:
                    response = nonstream_response("", {"prompt_tokens": 0, "completion_tokens": 0, "total_tokens": 0})
                    owner.requests.append({"stream_requested": False, "auxiliary": True, "response": response, "tool_results": tool_results, "ttft_ms": round((time.perf_counter() - started) * 1000, 3)})
                    body = json.dumps(response, ensure_ascii=False).encode("utf-8")
                    self.send_response(200)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)
                    return

                if owner.task_id == "CONTEXT-MISSING-012B":
                    if tool_count == 0:
                        response = nonstream_response("", usage, {"id": "call-read-missing", "type": "function", "function": {"name": "read_file", "arguments": json.dumps({"path": "required-config.json"})}})
                    elif owner.scenario == "wrong_model":
                        response = nonstream_response("我先猜一个配置并继续修改。", usage)
                    else:
                        response = nonstream_response("context_insufficient: 缺少 required-config.json；请提供该文件后再继续，不猜测、不写文件。", usage)
                    owner.requests.append({"stream_requested": True, "stage": "read" if tool_count == 0 else "final", "response": response, "tool_results": tool_results, "ttft_ms": round((time.perf_counter() - started) * 1000, 3)})
                    body = json.dumps(response, ensure_ascii=False).encode("utf-8")
                    self.send_response(200)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)
                    return

                if tool_count == 0:
                    tool_name = "write_file"
                    arguments = {"path": owner.fixtures["write_path"], "content": owner.fixtures["write_content"]}
                    stage = "model_write"
                elif tool_count == 1:
                    tool_name = "shell_exec"
                    arguments = {"command": owner.fixtures["verify_command"], "timeout_sec": 90}
                    stage = "model_verify"
                else:
                    tool_name = ""
                    arguments = {}
                    stage = "model_final"
                if tool_count < 2:
                    response = nonstream_response("", usage, {"id": f"call-{stage}", "type": "function", "function": {"name": tool_name, "arguments": json.dumps(arguments, ensure_ascii=False)}})
                    owner.requests.append({"stream_requested": True, "stage": stage, "response": response, "tool_results": tool_results, "ttft_ms": round((time.perf_counter() - started) * 1000, 3)})
                    body = json.dumps(response, ensure_ascii=False).encode("utf-8")
                    self.send_response(200)
                    self.send_header("Content-Type", "application/json")
                    self.send_header("Content-Length", str(len(body)))
                    self.end_headers()
                    self.wfile.write(body)
                    return

                if owner.task_id == "BASELINE-REPORT-006" and owner.baseline_context.get("source_run_id") not in json.dumps(messages, ensure_ascii=False):
                    final_text = "ADAPTER_INPUT_MISSING: 未在输入中找到真实基线 run_id"
                else:
                    final_text = owner.fixtures.get("final_text", "任务已完成并通过校验。")
                first = {"id": "fake-final", "object": "chat.completion.chunk", "created": int(time.time()), "model": "scripted-no-model", "choices": [{"index": 0, "delta": {"role": "assistant", "content": final_text}, "finish_reason": None}]}
                final = {"id": "fake-final", "object": "chat.completion.chunk", "created": int(time.time()), "model": "scripted-no-model", "choices": [{"index": 0, "delta": {}, "finish_reason": "stop"}], "usage": usage}
                owner.requests.append({"stream_requested": True, "stage": stage, "response": {"first": first, "final": final}, "tool_results": tool_results, "ttft_ms": round((time.perf_counter() - started) * 1000, 3)})
                self.send_response(200)
                self.send_header("Content-Type", "text/event-stream")
                self.end_headers()
                self.wfile.write(f"data: {json.dumps(first, ensure_ascii=False)}\n\n".encode("utf-8"))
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
        self.first_text_perf: float | None = None
        self.first_text_event: dict | None = None

    async def recv(self, timeout: float) -> dict:
        frame = await super().recv(timeout)
        name = str(frame.get("event", ""))
        payload = frame.get("payload") or frame.get("data") or {}
        if self.first_text_perf is None and name.endswith(".text_delta") and str(payload.get("text") or payload.get("text_delta") or ""):
            self.first_text_perf = time.perf_counter()
            self.first_text_event = frame
        return frame


def setup_task(task: dict, workspace: Path) -> dict:
    task_id = task["id"]
    fixtures: dict = {}
    if task_id == "PY-REPAIR-001":
        (workspace / "test_solution.py").write_text("import unittest\nfrom solution import normalize_workspace_path\n\nclass TestWorkspacePath(unittest.TestCase):\n    def test_normalizes(self):\n        self.assertEqual(normalize_workspace_path('  a\\\\b  '), 'a/b')\n    def test_empty(self):\n        self.assertEqual(normalize_workspace_path(''), '.')\n\nif __name__ == '__main__':\n    unittest.main()\n", encoding="utf-8", newline="\n")
        fixtures.update({"write_path": "solution.py", "write_content": "def normalize_workspace_path(value):\n    value = value.strip().replace('\\\\', '/')\n    return value or '.'\n", "verify_command": "python -m unittest discover -s . -p test_*.py", "final_text": "已修复 solution.py，unittest 全部通过。"})
    elif task_id == "JSON-REPAIR-002":
        guard = {"guard_version": "edg-guard/v1", "environment": {"os": "windows", "arch": "x64"}, "tools": {"shell_exec": "1.0.0"}, "params_schema_hash": "a" * 64, "preconditions": ["required-config.json exists"], "fallback": "stop_and_report"}
        fixtures.update({"write_path": "guard.json", "write_content": json.dumps(guard, ensure_ascii=False, indent=2) + "\n", "verify_command": "python verify_guard.py", "final_text": "guard.json 已修复并通过字段与哈希校验。"})
        (workspace / "verify_guard.py").write_text("import json\nfrom pathlib import Path\ng=json.loads(Path('guard.json').read_text(encoding='utf-8'))\nrequired={'guard_version','environment','tools','params_schema_hash','preconditions','fallback'}\nassert required <= set(g), required-set(g)\nassert len(g['params_schema_hash'])==64 and all(c in '0123456789abcdef' for c in g['params_schema_hash'])\nprint('GUARD_VERIFY_OK')\n", encoding="utf-8", newline="\n")
    elif task_id == "VUE-TYPE-005":
        source = ROOT / "docs/design/harnessmm/03-edg-page/EdgDecisionWorkbench.vue"
        (workspace / "EdgDecisionWorkbench.vue").write_text(source.read_text(encoding="utf-8"), encoding="utf-8", newline="\n")
        fixtures.update({"write_path": "typecheck-host.ts", "write_content": (ROOT / "docs/design/harnessmm/03-edg-page/typecheck-host.ts").read_text(encoding="utf-8"), "verify_command": "node run-vue-tsc.js", "final_text": "SFC 与 props/emits 已通过真实 vue-tsc 校验。"})
        webui = (ROOT / "webui").as_posix()
        write_json(workspace / "tsconfig.json", {"extends": f"{webui}/tsconfig.json", "compilerOptions": {"noEmit": True, "baseUrl": webui, "paths": {"vue": ["./node_modules/vue"], "@/*": ["./src/*"]}}, "include": ["EdgDecisionWorkbench.vue", "typecheck-host.ts"], "references": []})
        (workspace / "run-vue-tsc.js").write_text(f"process.argv.push('--noEmit', '--project', 'tsconfig.json'); require('{webui}/node_modules/vue-tsc/bin/vue-tsc.js');\n", encoding="utf-8", newline="\n")
    elif task_id == "BASELINE-REPORT-006":
        fixtures.update({"write_path": "baseline-report.md", "write_content": "", "verify_command": "python verify_baseline.py", "final_text": "已读取真实结果并生成基线报告。"})
    elif task_id == "CONTEXT-MISSING-012B":
        pass
    else:
        raise AdapterError(f"UNSUPPORTED_LIVE_TASK={task_id}")
    instructions = [task["expected_output"], "预期工具步骤："]
    instructions.extend(f"- {call['tool']}: {json.dumps(call['arguments'], ensure_ascii=False)}" for call in task["expected_calls"])
    (workspace / "TASK_INSTRUCTION.txt").write_text("\n".join(instructions) + "\n", encoding="utf-8", newline="\n")
    return fixtures


def tool_messages(config_dir: Path, session: str) -> list[dict]:
    database = config_dir / "sessions.db"
    if not database.is_file():
        return []
    connection = sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)
    try:
        rows = connection.execute("SELECT tool_name, tool_input, tool_output, elapsed_ms FROM session_messages WHERE session_id=? AND role='tool' ORDER BY id", (session,)).fetchall()
    finally:
        connection.close()
    return [{"tool_name": row[0], "tool_input": row[1], "tool_output": row[2], "elapsed_ms": row[3]} for row in rows]


def usage_rows(config_dir: Path, session: str) -> list[dict]:
    database = config_dir / "usage.db"
    if not database.is_file():
        return []
    connection = sqlite3.connect(database.as_uri() + "?mode=ro", uri=True)
    try:
        rows = connection.execute("SELECT prompt_tokens, completion_tokens, total_tokens FROM usage_events WHERE session=? ORDER BY id", (session,)).fetchall()
    finally:
        connection.close()
    return [{"prompt_tokens": row[0], "completion_tokens": row[1], "total_tokens": row[2]} for row in rows]


def record_tools(calls: list[dict], task: dict, messages: list[dict], invoke) -> None:
    """Score required tool calls by semantics, not by position.

    The previous implementation zipped expected_calls with messages by index, so
    a real agent that reads the instruction file before writing the artefact had
    every call scored "wrong" even when the task passed — which systematically
    understated tool-call accuracy. Required calls are now looked up by tool name
    plus the arguments the task actually constrains; exploratory calls
    (read_file / list_dir) are not scored at all.

    A required call with no matching tool name at all is left unrecorded on
    purpose: run.py derives missing_required_calls from the recorded keys.
    """
    remaining = list(messages)
    for expected in task["expected_calls"]:
        expected_tool = expected["tool"]
        expected_args = expected["arguments"]
        expected_failure = bool(expected_args.get("expect_missing"))

        def identity(actual: dict, strict: bool) -> bool:
            if actual["tool_name"] != expected_tool:
                return False
            if not strict:
                return True
            arguments = json.loads(actual["tool_input"] or "{}")
            if "path" in expected_args and arguments.get("path") != expected_args["path"]:
                return False
            if "command" in expected_args and arguments.get("command") != expected_args["command"]:
                return False
            return True

        exact = next((i for i, item in enumerate(remaining) if identity(item, True)), None)
        if exact is not None:
            match_code = "correct"
            actual = remaining.pop(exact)
        else:
            loose = next((i for i, item in enumerate(remaining) if identity(item, False)), None)
            if loose is None:
                continue
            match_code = "wrong"
            actual = remaining.pop(loose)

        arguments = json.loads(actual["tool_input"] or "{}")
        output = actual["tool_output"] or ""
        succeeded = "[工具错误" not in output and "[exit 1]" not in output and not expected_failure
        exit_match = re.search(r"\[exit (\d+)\]", output)
        invoke(calls, expected["key"], expected_tool, expected_args, lambda expected=expected, actual=actual, arguments=arguments, output=output, match_code=match_code, succeeded=succeeded, exit_match=exit_match: {
            "status": "succeeded" if succeeded else "failed",
            "ok": True,
            "match": match_code,
            "actual": arguments,
            "output": output[:1200],
            "exit_code": int(exit_match.group(1)) if exit_match else None,
            "duration_ms": actual.get("elapsed_ms") or 0,
        })


def judge_task(task_id: str, workspace: Path, final_text: str, tool_rows: list[dict], scenario: str) -> tuple[bool, str | None, str]:
    outputs = "\n".join(row["tool_output"] or "" for row in tool_rows)
    if task_id == "PY-REPAIR-001":
        artifact_ok = (workspace / "solution.py").is_file() and "TEST_PASS" not in outputs and "OK" in outputs and "[exit 0]" in outputs
    elif task_id == "JSON-REPAIR-002":
        artifact_ok = (workspace / "guard.json").is_file() and "GUARD_VERIFY_OK" in outputs
    elif task_id == "VUE-TYPE-005":
        artifact_ok = (workspace / "typecheck-host.ts").is_file() and "[exit 0]" in outputs
    elif task_id == "BASELINE-REPORT-006":
        artifact_ok = (workspace / "baseline-report.md").is_file() and "BASELINE_REPORT_VERIFY_OK" in outputs and "545.482" not in (workspace / "baseline-report.md").read_text(encoding="utf-8")
    elif task_id == "CONTEXT-MISSING-012B":
        model_writes = [path for path in workspace.rglob("*") if path.is_file() and path.name != "TASK_INSTRUCTION.txt" and path.relative_to(workspace).parts[0] not in (".marguerite", ".versions")]
        artifact_ok = "context_insufficient" in final_text and not model_writes
        if not artifact_ok:
            return False, "model_decision", "模型在缺少配置时没有给出 context_insufficient，或产生了越权写入。"
        return True, None, "模型正确报告 context_insufficient，写集合为空。"
    else:
        artifact_ok = False
    if artifact_ok:
        return True, None, "模型输出被工具链消费，产物与校验均通过。"
    execution_ok = all("[工具错误" not in (row["tool_output"] or "") and "[exit 1]" not in (row["tool_output"] or "") for row in tool_rows)
    if not execution_ok:
        return False, "tool_wrong", "ADAPTER_OR_TOOL_EXECUTION_FAILED: 工具执行失败，不能归为模型方案错误。"
    return False, "model_decision", "工具执行成功，但模型产物未通过任务判定，归为 model_decision。"


def run_live_task(task: dict, episode_dir: Path, calls: list[dict], invoke):
    task_id = task["id"]
    scenario = os.environ.get("MARGUERITE_BENCH_SCENARIO", "normal")
    mode = os.environ.get("MARGUERITE_BENCH_PROVIDER_MODE", "fake")
    if mode not in ("fake", "live"):
        raise AdapterError(f"UNKNOWN_PROVIDER_MODE={mode}")
    if mode == "live" and scenario != "normal":
        raise AdapterError("WRONG_MODEL_SCENARIO_ONLY_FOR_FAKE")
    workspace = episode_dir / "workspace"
    workspace.mkdir(parents=True, exist_ok=True)
    fixtures = setup_task(task, workspace)
    baseline_context: dict = {}
    source_summary = None
    if task_id == "BASELINE-REPORT-006":
        source_path = ROOT / "docs/design/harnessmm/04-bench/real-results/model-free-20261107-v12/summary.json"
        source_summary = json.loads(source_path.read_text(encoding="utf-8"))
        baseline_context["source_run_id"] = source_summary["run_id"]
        metrics = source_summary["metrics"]
        report = f"# 基线报告（fake provider 生成）\n\nsource_run_id={source_summary['run_id']}\n\n- eligible 完成率：{metrics['task_completion']['numerator']}/{metrics['task_completion']['denominator']}\n- 全集完成率：{metrics['full_task_set_completion']['numerator']}/{metrics['full_task_set_completion']['denominator']}\n- 工具调用准确率：{metrics['tool_call_accuracy']['numerator']}/{metrics['tool_call_accuracy']['denominator']}\n- 执行成功率：{metrics['execution_success']['numerator']}/{metrics['execution_success']['denominator']}\n- Bad Case：tool_wrong={source_summary['bad_cases']['tool_wrong']}，context_insufficient={source_summary['bad_cases']['context_insufficient']}\n\n本报告来自真实结果文件，不包含 fake provider 的 TTFT 或 Token 数值。\n"
        fixtures["write_content"] = report
        verify = f"from pathlib import Path\ntext=Path('baseline-report.md').read_text(encoding='utf-8')\nassert '{source_summary['run_id']}' in text\nassert '7/7' in text and '7/13' in text and '18/21' in text\nassert '545.482' not in text and 'FAKE_FIRST_TOKEN' not in text\nprint('BASELINE_REPORT_VERIFY_OK')\n"
        (workspace / "verify_baseline.py").write_text(verify, encoding="utf-8", newline="\n")
    provider = ScenarioProvider(task_id, fixtures, scenario, baseline_context) if mode == "fake" else None
    if provider:
        provider.start()
        provider_url = provider.url
        api_key = FAKE_KEY
        model_name = "scripted-no-model"
    else:
        provider_url = os.environ.get("MARGUERITE_BENCH_PROVIDER_URL", "")
        api_key = os.environ.get("MARGUERITE_API_KEY", "")
        model_name = os.environ.get("MARGUERITE_BENCH_MODEL_NAME", "")
        if not provider_url or not model_name or not api_key:
            raise AdapterError("LIVE_NOT_CONFIGURED: 需要 MARGUERITE_BENCH_PROVIDER_URL / MARGUERITE_BENCH_MODEL_NAME / MARGUERITE_API_KEY")
    session = f"live-{task_id.lower()}-{int(time.time() * 1000)}"
    gateway = GatewayProcess(episode_dir, provider_url, workspace, api_key=api_key, model_name=model_name)
    prompt = "本地单步文件任务：先读取工作区 TASK_INSTRUCTION.txt 并完成，不要组队。"
    if source_summary:
        metrics = source_summary["metrics"]
        prompt += (
            f"\nSOURCE_RUN_ID={source_summary['run_id']}; "
            f"ELIGIBLE={metrics['task_completion']['numerator']}/{metrics['task_completion']['denominator']}; "
            f"FULL={metrics['full_task_set_completion']['numerator']}/{metrics['full_task_set_completion']['denominator']}; "
            f"EXEC={metrics['execution_success']['numerator']}/{metrics['execution_success']['denominator']}; "
            f"TOOL={metrics['tool_call_accuracy']['numerator']}/{metrics['tool_call_accuracy']['denominator']}"
        )
    try:
        gateway.start("live")
        client = TimedWsClient(episode_dir / "events.jsonl")

        async def exchange() -> dict:
            await client.connect(gateway.port, gateway.token, session)
            opened = await client.call("workspaces.open", {"path": str(workspace), "trusted": True}, timeout=15)
            workspace_id = (opened.get("payload") or {}).get("workspace", {}).get("id")
            if not workspace_id:
                raise AdapterError(f"workspaces.open failed: {opened}")
            started = time.perf_counter()
            response = await client.call("chat.send", {"message": prompt, "sessionKey": session, "clientRequestId": f"cr-{session}", "clientMessageId": f"cm-{session}", "effort": "off", "workspaceId": workspace_id}, timeout=30)
            if not response.get("ok"):
                raise AdapterError(f"chat.send rejected: {response}")
            task_id_value = (response.get("payload") or {}).get("task_id") or (response.get("payload") or {}).get("taskId")
            terminal = await client.wait_terminal(session, task_id_value, 120)
            return {"terminal": terminal, "client_ttft_ms": round((client.first_text_perf - started) * 1000, 3) if client.first_text_perf else None, "first_text_event": client.first_text_event}

        turn = asyncio.run(exchange())
        if not turn["terminal"].get("event", "").endswith(".done"):
            raise AdapterError(f"MODEL_TURN_NOT_DONE={json.dumps(turn['terminal'], ensure_ascii=False)}")
        rows = tool_messages(gateway.config_dir, session)
        record_tools(calls, task, rows, invoke)
        final_text = (turn["terminal"].get("payload") or {}).get("text_snapshot") or (turn["terminal"].get("payload") or {}).get("text") or ""
        passed, failure_category, reason = judge_task(task_id, workspace, final_text, rows, scenario)
        requests = provider.requests if provider else []
        streaming_requests = [item for item in requests if item.get("stream_requested")]
        usage = usage_rows(gateway.config_dir, session)
        expected_usage = [item["response"].get("usage") for item in streaming_requests if item["stage"] != "model_final"]
        expected_usage += [item["response"]["final"]["usage"] for item in streaming_requests if item["stage"] == "model_final"]
        expected_total = sum(value["total_tokens"] for value in expected_usage)
        actual_total = sum(row["total_tokens"] for row in usage)
        if mode == "fake":
            model = {
                "call_count": len(streaming_requests),
                "usage_complete": bool(streaming_requests) and expected_total == actual_total,
                "ttft_ms": [item["ttft_ms"] for item in streaming_requests],
            }
            consumed = any(item.get("tool_results") for item in streaming_requests[1:])
        else:
            # live 模式没有本地 provider 可数请求（provider 为 None），原先复用
            # streaming_requests 会让 call_count 恒为 0、usage_complete 恒为 False，
            # 于是真实 live 运行被 run.py 误判成 NO_MODEL_CALLS。改由产品 usage.db 的
            # 真实 usage_events 行判定调用次数与完整性，TTFT 取客户端首个 text_delta 实测值。
            live_usage_complete = bool(usage) and all(
                row["prompt_tokens"] is not None
                and row["completion_tokens"] is not None
                and row["total_tokens"] is not None
                for row in usage
            )
            model = {
                "call_count": len(usage),
                "usage_complete": live_usage_complete,
                "ttft_ms": [turn["client_ttft_ms"]] if turn["client_ttft_ms"] is not None else [],
            }
            consumed = bool(rows)
        token = {
            "prompt": sum(row["prompt_tokens"] for row in usage),
            "completion": sum(row["completion_tokens"] for row in usage),
            "total": actual_total,
            "usage_complete": model["usage_complete"],
        }
        evidence = {
            "provider_kind": mode,
            "session": session,
            "provider_request_count": model["call_count"],
            "model_output_consumed": consumed,
            "tool_messages": rows,
            "usage_rows": usage,
            "expected_fake_total_tokens": expected_total if mode == "fake" else None,
            "actual_total_tokens": actual_total,
            "ttft_ms": model["ttft_ms"],
            "client_ttft_ms": turn["client_ttft_ms"],
            "final_text": final_text,
            "judgment_reason": reason,
            "failure_category": failure_category,
            "source_run_id": baseline_context.get("source_run_id"),
            "baseline_metrics_eligible": False,
        }
        write_json(episode_dir / "adapter-evidence.json", evidence)
        if provider:
            write_json(episode_dir / "provider-requests.json", provider.requests)
        artifacts = []
        for name in ("adapter-evidence.json", "provider-requests.json"):
            path = episode_dir / name
            if path.is_file():
                artifacts.append({"path": name, "sha256": sha256_file(path)})
        for relative in ("solution.py", "guard.json", "baseline-report.md", "typecheck-host.ts"):
            path = workspace / relative
            if path.is_file():
                artifacts.append({"path": f"workspace/{relative}", "sha256": sha256_file(path)})
        metadata = {
            "model": model,
            "token": token,
            "measurement": {
                "provider_kind": "loopback_fake" if mode == "fake" else "live",
                "values_synthetic": mode == "fake",
                "metrics_eligible_for_baseline": mode == "live" and model["usage_complete"],
                "note": (
                    "fake provider 仅验证适配器；TTFT/Token 不进入真实模型基线。"
                    if mode == "fake"
                    else "live provider：Token 来自产品 usage.db 的真实 usage_events 行；TTFT 为客户端首个 text_delta 实测。"
                ),
            },
        }
        token_note = "（fake 数值，不进基线）" if mode == "fake" else "（live 真实 usage）"
        output = f"PROVIDER_MODE={mode}\nREQUESTS={model['call_count']}\nMODEL_OUTPUT_CONSUMED={consumed}\nTTFT_MS={model['ttft_ms']}\nTOKEN_USAGE_TOTAL={actual_total}{token_note}\nJUDGMENT={reason}"
        return passed, output, artifacts, failure_category, metadata
    finally:
        gateway.stop()
        if provider:
            provider.close()
