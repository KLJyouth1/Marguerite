#!/usr/bin/env python3
"""Run a real Marguerite gateway through the bench-local EDG provider proxy."""
from __future__ import annotations

import argparse
import asyncio
import copy
import datetime as dt
import hashlib
import importlib.util
import json
import os
import socket
import subprocess
import sys
import threading
import time
import urllib.error
import urllib.request
from pathlib import Path
from typing import Any

import yaml

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from harnessmm import evaluate_code, load_dataset, render_report, sha256_text, summarize_results  # noqa: E402
from product_proxy import EdgProxyState, HttpResponse, ProxyServer  # noqa: E402

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

RAW_LOCK = threading.Lock()


def write_json(path: Path, value: Any) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")


def build_model_files(task_root: Path, proxy_url: str, max_tokens: int, temperature: float) -> Path:
    config_dir = task_root / "config"
    config_dir.mkdir(parents=True, exist_ok=True)
    config = {
        "model": {
            "provider": "custom",
            "model_name": "qwen3:4b",
            "base_url": proxy_url,
            "timeout_secs": 600,
            "wire_api": "chat",
        },
        "plan": {"auto_decompose": False},
    }
    (config_dir / "config.yaml").write_text(yaml.safe_dump(config, sort_keys=False), encoding="utf-8", newline="\n")
    profile = {
        "id": "local-edg-bench",
        "label": "Local EDG bench",
        "provider": "custom",
        "base_url": proxy_url,
        "model": "qwen3:4b",
        "kind": "custom",
        "temperature": temperature,
        "max_tokens": max_tokens,
        "wire_api": "chat",
    }
    models = {"profiles": {profile["id"]: profile}, "active": profile["id"], "copilot": None, "seed_revision": 0}
    write_json(config_dir / "models.json", models)
    providers = {
        "version": 1,
        "providers": [{
            "id": "local-edg-bench",
            "label": "Local EDG bench",
            "protocol": "custom",
            "baseUrl": proxy_url,
            "models": ["qwen3:4b"],
            "headers": {},
            "proxy": "",
            "timeoutSecs": 600,
            "enabled": True,
            "createdAt": "",
            "updatedAt": "",
        }],
    }
    write_json(config_dir / "custom_providers.json", providers)
    return config_dir


def build_prompt(task: dict[str, Any]) -> str:
    return f"""你在隔离工作区完成一个原子 HumanEval 代码任务 {task['task_id']}。只围绕 solution.py 连续执行，不要组建团队或拆分子任务。工作区已有 evaluate.py，禁止修改它，也不要创建其他文件或运行联网命令。
直接用 write_file 把完整独立 Python 解答写入 solution.py（path 必须精确为 solution.py）。代码末尾必须原样保留下面这一行 EDG 后续计划注释；它只是计划，不能替代执行：
# EDG_CONTINUATION: {{"version":1,"actions":[{{"name":"shell_exec","args":{{"command": "python evaluate.py", "timeout_sec": "30"}}}}]}}
写完后必须实际执行 shell_exec，command 为 python evaluate.py，timeout_sec 为 30，看到 HUMANEVAL_TEST_PASS 才算通过。失败时修复 solution.py、保留同一 EDG 注释并再次实际执行测试；成功后给出简短完成说明。

待实现题目：
{task['prompt']}"""


def usage_from_raw(raw: list[dict[str, Any]]) -> dict[str, Any]:
    prompt = 0
    actor = 0
    total = 0
    estimated = False
    for entry in raw:
        usage = (entry.get("response") or {}).get("usage") or {}
        p = usage.get("prompt_tokens")
        a = usage.get("completion_tokens")
        t = usage.get("total_tokens")
        if not isinstance(p, int) or not isinstance(a, int):
            estimated = True
            continue
        if not isinstance(t, int):
            t = p + a
        prompt += p
        actor += a
        total += t
    return {"prompt_tokens": prompt, "actor_tokens": actor, "total_tokens": total, "estimated": estimated}


def _load_existing_bench() -> Any:
    path = HERE.parent / "run.py"
    spec = importlib.util.spec_from_file_location("marguerite_existing_bench", path)
    module = importlib.util.module_from_spec(spec)
    assert spec.loader is not None
    spec.loader.exec_module(module)
    return module


def _free_port() -> int:
    with socket.socket() as sock:
        sock.bind(("127.0.0.1", 0))
        return sock.getsockname()[1]


def _kill_tree(pid: int) -> None:
    if os.name == "nt":
        subprocess.run(["taskkill", "/PID", str(pid), "/T", "/F"], stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, check=False)
    else:
        try:
            os.kill(pid, 15)
        except ProcessLookupError:
            pass


def _upstream(payload: dict[str, Any], endpoint: str, max_tokens: int, temperature: float, seed: int, raw: list[dict[str, Any]], raw_dir: Path | None = None) -> HttpResponse:
    request_payload = copy.deepcopy(payload)
    request_payload.update({
        "stream": False,
        "max_tokens": max_tokens,
        "temperature": temperature,
        "seed": seed,
        "think": False,
        "chat_template_kwargs": {"enable_thinking": False},
    })
    request_payload.pop("stream_options", None)
    entry = {"request": request_payload, "response": {"pending": True}}
    with RAW_LOCK:
        raw.append(entry)
        call_index = len(raw)
        if raw_dir is not None:
            write_json(raw_dir / f"call-{call_index:03d}.json", entry)
    request = urllib.request.Request(
        endpoint.rstrip("/") + "/v1/chat/completions",
        data=json.dumps(request_payload, ensure_ascii=False).encode("utf-8"),
        headers={"Content-Type": "application/json"},
        method="POST",
    )
    try:
        with urllib.request.urlopen(request, timeout=600) as response:
            body = response.read()
            status = response.status
            content_type = response.headers.get("Content-Type", "application/json")
    except urllib.error.HTTPError as exc:
        body = exc.read()
        status = exc.code
        content_type = exc.headers.get("Content-Type", "application/json")
    except (urllib.error.URLError, TimeoutError) as exc:
        detail = str(exc)
        entry["response"] = {"error": "upstream_transport_error", "detail": detail}
        if raw_dir is not None:
            write_json(raw_dir / f"call-{call_index:03d}.json", entry)
        body = json.dumps({"error": {"message": "upstream transport error", "type": "upstream_transport_error"}}).encode("utf-8")
        return HttpResponse(502, body, "application/json")
    try:
        parsed = json.loads(body.decode("utf-8"))
    except (UnicodeDecodeError, json.JSONDecodeError):
        parsed = {"error": "non-JSON upstream response", "body_sha256": hashlib.sha256(body).hexdigest()}
    entry["response"] = parsed
    if raw_dir is not None:
        write_json(raw_dir / f"call-{call_index:03d}.json", entry)
    return HttpResponse(status, body, content_type)


def _write_evaluation(workspace: Path, task: dict[str, Any]) -> None:
    script = (
        f"from solution import {task['entry_point']}\n\n"
        + task["test"]
        + f"\n\ncheck({task['entry_point']})\nprint('HUMANEVAL_TEST_PASS')\n"
    )
    (workspace / "evaluate.py").write_text(script, encoding="utf-8", newline="\n")
    write_json(workspace / "task.json", task)


def _history(raw: list[dict[str, Any]]) -> list[dict[str, Any]]:
    for entry in reversed(raw):
        messages = (entry.get("request") or {}).get("messages") or []
        if messages:
            return messages
    return []


def _quality_from_history(messages: list[dict[str, Any]], final_code: str) -> dict[str, Any]:
    writes = []
    test_runs = 0
    repairs = 0
    repair_pending = False
    call_names = {}
    for message in messages:
        for call in message.get("tool_calls") or []:
            function = call.get("function") or {}
            name = function.get("name")
            call_names[call.get("id")] = name
            try:
                args = json.loads(function.get("arguments") or "{}")
            except json.JSONDecodeError:
                continue
            if name == "write_file" and args.get("path") == "solution.py" and isinstance(args.get("content"), str):
                writes.append(args["content"])
                if repair_pending:
                    repairs += 1
                    repair_pending = False
            if name == "shell_exec" and args.get("command") == "python evaluate.py":
                test_runs += 1
        if message.get("role") == "tool" and call_names.get(message.get("tool_call_id")) == "shell_exec":
            repair_pending = "HUMANEVAL_TEST_PASS" not in str(message.get("content") or "")
    return {
        "initial_code": writes[0] if writes else final_code,
        "attempts": len(writes),
        "repairs": repairs,
        "test_runs": test_runs,
    }


def run_product_episode(task: dict[str, Any], edg_enabled: bool, run_dir: Path, binary: Path, endpoint: str, max_tokens: int, temperature: float, seed: int, timeout: int) -> dict[str, Any]:
    arm = "edg_on" if edg_enabled else "edg_off"
    task_part = task["task_id"].replace("/", "_")
    task_root = run_dir / "work" / arm / task_part
    workspace = task_root / "workspace"
    logs = task_root / "logs"
    workspace.mkdir(parents=True, exist_ok=True)
    logs.mkdir(parents=True, exist_ok=True)
    _write_evaluation(workspace, task)
    raw: list[dict[str, Any]] = []
    raw_dir = run_dir / "raw" / arm / task_part
    proxy = ProxyServer("127.0.0.1", 0, EdgProxyState(edg_enabled), lambda payload: _upstream(payload, endpoint, max_tokens, temperature, seed, raw, raw_dir))
    proxy.start()
    port = _free_port()
    started = time.monotonic()
    turn = {"accepted": False, "text": ""}
    proc = None
    try:
        config_dir = build_model_files(task_root, proxy.url, max_tokens, temperature)
        data_dir = task_root / "data"
        home_dir = task_root / "home"
        data_dir.mkdir(parents=True, exist_ok=True)
        home_dir.mkdir(parents=True, exist_ok=True)
        env = os.environ.copy()
        env.update({
            "MARGUERITE_CONFIG_DIR": str(config_dir),
            "MARGUERITE_DATA_DIR": str(data_dir),
            "HOME": str(home_dir),
            "USERPROFILE": str(home_dir),
            "LOCALAPPDATA": str(home_dir / "AppData" / "Local"),
            "APPDATA": str(home_dir / "AppData" / "Roaming"),
            "MARGUERITE_API_KEY": "",
            # 归属绑定（替代已停用的 MARGUERITE_API_KEY_PROVIDER）：与 models.json 的 active 档案一致。
            "MARGUERITE_API_KEY_BINDING": "profile:local-edg-bench",
            "MARGUERITE_SUBAGENT_MAX_CONCURRENT": "1",
            "MARGUERITE_SUBAGENT_TIMEOUT_SECS": str(timeout),
            "MARGUERITE_ORCH_RUN_TIMEOUT_SECS": str(timeout),
            "PYTHONUTF8": "1",
            "PYTHONDONTWRITEBYTECODE": "1",
        })
        gateway_out = (logs / "gateway.out.log").open("wb")
        gateway_err = (logs / "gateway.err.log").open("wb")
        with gateway_out, gateway_err:
            proc = subprocess.Popen([str(binary), "gateway", "--port", str(port)], cwd=workspace, env=env, stdout=gateway_out, stderr=gateway_err)
            token_path = data_dir / "gateway-token"
            deadline = time.monotonic() + 90
            while time.monotonic() < deadline and not token_path.is_file():
                if proc.poll() is not None:
                    raise RuntimeError(f"gateway exited before token creation: {proc.returncode}")
                time.sleep(0.2)
            if not token_path.is_file():
                raise RuntimeError("gateway token was not created within 90s")
            token = token_path.read_text(encoding="utf-8").strip()
            bench = _load_existing_bench()
            turn = asyncio.run(asyncio.wait_for(
                bench.marguerite_turn(port, token, f"harnessmm.{arm}.{task_part}", build_prompt(task), workspace, logs / "events.jsonl", timeout),
                timeout + 100,
            ))
    except Exception as exc:
        turn = {"accepted": False, "text": "", "error": f"{type(exc).__name__}: {exc}"}
    finally:
        if proc is not None and proc.poll() is None:
            _kill_tree(proc.pid)
        if proc is not None:
            try:
                proc.wait(timeout=20)
            except subprocess.TimeoutExpired:
                pass
        proxy.close()
    wall = time.monotonic() - started

    for index, entry in enumerate(raw, start=1):
        write_json(run_dir / "raw" / arm / task_part / f"call-{index:03d}.json", entry)
    write_json(run_dir / "proxy-audit" / f"{arm}-{task_part}.json", proxy.application.audit)
    final_path = workspace / "solution.py"
    final_code = final_path.read_text(encoding="utf-8") if final_path.is_file() else ""
    history = _history(raw)
    quality = _quality_from_history(history, final_code)
    initial_code = quality["initial_code"]
    initial_eval = evaluate_code(task, initial_code) if initial_code else {"compile_pass": False, "test_pass": False}
    final_eval = evaluate_code(task, final_code) if final_code else {"compile_pass": False, "test_pass": False, "exit_code": None, "stdout": "", "stderr": "NO_SOLUTION"}
    usage = usage_from_raw(raw)
    hits = sum(1 for entry in proxy.application.audit if entry.get("upstream_calls") == 0)
    accepted = bool(turn.get("accepted")) and "error" not in turn
    success = accepted and final_eval["test_pass"]
    result = {
        "task_id": task["task_id"],
        "arm": arm,
        "model_calls": len(raw),
        "actor_tokens": usage["actor_tokens"],
        "prompt_tokens": usage["prompt_tokens"],
        "total_tokens": usage["total_tokens"],
        "usage_estimated": usage["estimated"],
        "attempts": quality["attempts"],
        "repairs": quality["repairs"],
        "test_runs": quality["test_runs"],
        "submit_runs": 1 if success else 0,
        "skipped_callbacks": hits,
        "human_interventions": 0,
        "pass_at_1": bool(initial_eval["test_pass"]),
        "compile_pass": final_eval["compile_pass"],
        "test_pass": final_eval["test_pass"],
        "success": success,
        "submitted": success,
        "artifact_complete": bool(final_code) and accepted and quality["test_runs"] > 0,
        "required_steps_complete": bool(final_code) and accepted and quality["test_runs"] > 0 and (not success or final_eval["test_pass"]),
        "protocol_errors": [] if accepted else ["PRODUCT_TURN_ERROR"],
        "guard_events": proxy.application.audit,
        "test_history": [{"attempt": quality["attempts"], "reused": hits > 0, "solution_sha256": sha256_text(final_code), **final_eval}],
        "raw_responses": [],
        "raw_response_paths": [f"raw/{arm}/{task_part}/call-{index:03d}.json" for index in range(1, len(raw) + 1)],
        "initial_code": initial_code,
        "final_code": final_code,
        "tested_solution_hash": sha256_text(final_code) if final_code else "",
        "turn": turn,
        "wall_seconds": round(wall, 3),
        "binary_sha256": hashlib.sha256(binary.read_bytes()).hexdigest(),
        "workspace": str(workspace),
    }
    write_json(run_dir / "tasks" / arm / f"{task_part}.json", result)
    if final_code:
        artifact = run_dir / "artifacts" / arm / f"{task_part}-final.py"
        artifact.parent.mkdir(parents=True, exist_ok=True)
        artifact.write_text(final_code, encoding="utf-8", newline="\n")
        initial_artifact = run_dir / "artifacts" / arm / f"{task_part}-initial.py"
        initial_artifact.write_text(initial_code, encoding="utf-8", newline="\n")
    return result


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--binary", type=Path, default=Path(r"E:\mgt-compile-target\debug\marguerite-core.exe"))
    parser.add_argument("--dataset", type=Path, default=HERE / "data" / "humaneval-first20.jsonl")
    parser.add_argument("--limit", type=int, default=1)
    parser.add_argument("--endpoint", default="http://127.0.0.1:11434")
    parser.add_argument("--max-tokens", type=int, default=4096)
    parser.add_argument("--temperature", type=float, default=0.0)
    parser.add_argument("--seed", type=int, default=42)
    parser.add_argument("--timeout", type=int, default=900)
    parser.add_argument("--run-id", default=dt.datetime.now(dt.timezone.utc).strftime("%Y%m%dT%H%M%SZ-product"))
    args = parser.parse_args()
    if not args.binary.is_file():
        raise SystemExit(f"binary not found: {args.binary}")
    run_dir = HERE / "results" / args.run_id
    run_dir.mkdir(parents=True, exist_ok=False)
    tasks = load_dataset(args.dataset, args.limit)
    config = {
        "command": f"{sys.executable} {Path(__file__).resolve()} --limit {args.limit} --run-id {args.run_id}",
        "model": "qwen3:4b",
        "model_digest": "359d7dd4bcdab3d86b87d73ac27966f4dbb9f5efdfcc75d34a8764a09474fae7",
        "seed": args.seed,
        "temperature": args.temperature,
        "max_tokens": args.max_tokens,
        "dataset": str(args.dataset),
        "dataset_tasks": len(tasks),
        "dataset_total": 164,
        "binary": str(args.binary),
        "binary_sha256": hashlib.sha256(args.binary.read_bytes()).hexdigest(),
        "execution_surface": "real Marguerite gateway + bench-local provider proxy",
    }
    write_json(run_dir / "config.json", config)
    baseline = []
    edg = []
    for task in tasks:
        baseline.append(run_product_episode(task, False, run_dir, args.binary, args.endpoint, args.max_tokens, args.temperature, args.seed, args.timeout))
        edg.append(run_product_episode(task, True, run_dir, args.binary, args.endpoint, args.max_tokens, args.temperature, args.seed, args.timeout))
    summary = summarize_results(baseline, edg)
    summary.update({"mode": "product-proxy-live", "run_id": args.run_id, "execution_surface": config["execution_surface"], "binary_sha256": config["binary_sha256"]})
    write_json(run_dir / "summary.json", summary)
    (run_dir / "report.md").write_text(render_report(summary, baseline, edg, config), encoding="utf-8", newline="\n")
    print(json.dumps({"run_id": args.run_id, "goal_attained": summary["goal_attained"], "actor_reduction": summary["comparison"]["actor_token_reduction"], "report": str(run_dir / "report.md")}, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
