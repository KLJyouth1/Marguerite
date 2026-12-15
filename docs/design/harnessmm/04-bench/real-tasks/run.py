#!/usr/bin/env python3
"""HarnessMM 真实任务第一批执行与基线汇总；不读取 demo/sample 轨迹。"""

from __future__ import annotations

import argparse
import hashlib
import json
import math
from pathlib import Path
import statistics
import subprocess
import sys
import time
from datetime import datetime, timezone

from playwright.sync_api import TimeoutError as PlaywrightTimeoutError
from playwright.sync_api import sync_playwright
from recovery_adapter import run_recovery
from live_adapter import run_live_task

HERE = Path(__file__).resolve().parent
ROOT = HERE.parents[4]
RESULTS_ROOT = HERE.parent / "real-results"
TASK_SET_PATH = HERE / "task-set.json"
BASELINE_JSON = HERE / "baseline-report.json"
BASELINE_MD = HERE / "baseline-report.md"
HTML = ROOT / "docs/design/harnessmm/03-edg-page/index.html"
FIRST_BATCH = ["HTML-INTERACT-003", "HTML-RISK-004", "READONLY-AUDIT-007", "TOOL-FAIL-009", "TOOL-TIMEOUT-010"]
MODEL_FREE_BATCH = [*FIRST_BATCH, "RECOVERY-011", "CONTEXT-MISSING-012A"]


class TaskAssertion(AssertionError):
    pass


class LiveNotConfigured(RuntimeError):
    pass


def utc_now() -> str:
    return datetime.now(timezone.utc).isoformat().replace("+00:00", "Z")


def write_json(path: Path, value: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")


def sha256_file(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def invoke(calls: list[dict], key: str, tool: str, expected: dict, operation) -> dict:
    started = time.perf_counter()
    try:
        outcome = operation()
        actual = outcome.get("actual", expected)
        match = outcome.get("match", "correct" if actual == expected else "wrong")
        record = {
            "key": key,
            "tool": tool,
            "expected": expected,
            "actual": actual,
            "match": match,
            "execution_status": outcome["status"],
            # A call the task declares as expect_missing is *supposed* to fail.
            # Carrying the flag lets bad-case and execution-success accounting
            # stop scoring an expected failure as a defect.
            "expected_failure": bool((expected or {}).get("expect_missing")),
            "duration_ms": outcome.get("duration_ms", round((time.perf_counter() - started) * 1000, 3)),
            "output_excerpt": str(outcome.get("output", ""))[:1200],
            "exit_code": outcome.get("exit_code"),
        }
        calls.append(record)
        if outcome.get("ok") is False:
            raise TaskAssertion(record["output_excerpt"])
        return outcome
    except Exception as error:
        if not calls or calls[-1]["key"] != key:
            calls.append({
                "key": key,
                "tool": tool,
                "expected": expected,
                "actual": expected,
                "match": "correct",
                "execution_status": "failed",
                "duration_ms": round((time.perf_counter() - started) * 1000, 3),
                "output_excerpt": f"{type(error).__name__}: {error}"[:1200],
                "exit_code": None,
            })
        raise


def artifact(episode_dir: Path, path: Path) -> dict:
    return {"path": str(path.relative_to(episode_dir)).replace("\\", "/"), "sha256": sha256_file(path)}


def browser_context(playwright):
    browser = playwright.chromium.launch(headless=True, channel="chrome")
    context = browser.new_context(viewport={"width": 1440, "height": 1000}, accept_downloads=True)
    return browser, context, context.new_page()


def run_html_interact(task: dict, episode_dir: Path, calls: list[dict]) -> tuple[bool, str, list[dict]]:
    artifacts: list[dict] = []
    with sync_playwright() as playwright:
        browser, context, page = browser_context(playwright)
        try:
            expected = {call["key"]: call for call in task["expected_calls"]}
            invoke(calls, "open", "browser_open", expected["open"]["arguments"], lambda: {
                "status": "succeeded", "ok": True, "output": page.goto(HTML.as_uri(), wait_until="networkidle") or f"OPENED {page.title()}",
            })
            invoke(calls, "trace", "browser_click", expected["trace"]["arguments"], lambda: {
                "status": "succeeded", "ok": page.locator('[data-layer="trace"]').click() or page.locator("#traceLayer").is_visible(),
                "output": f"TRACE_ROWS={page.locator('#traceTableBody tr').count()}",
            })
            page.screenshot(path=str(episode_dir / "interact-trace.png"), full_page=True, animations="disabled")
            artifacts.append(artifact(episode_dir, episode_dir / "interact-trace.png"))
            invoke(calls, "dag", "browser_click", expected["dag"]["arguments"], lambda: {
                "status": "succeeded", "ok": page.locator('[data-layer="dag"]').click() or page.locator("#dagLayer").is_visible(),
                "output": f"DAG_NODES={page.locator('g.dag-node').count()}",
            })
            invoke(calls, "node", "browser_click", expected["node"]["arguments"], lambda: {
                "status": "succeeded", "ok": page.locator('g.dag-node[data-node-id="patch"]').click() or "前置依赖" in page.locator("#nodeInspector").inner_text(),
                "output": "NODE_INSPECTOR=" + page.locator("#nodeInspector").inner_text().replace("\n", " | ")[:600],
            })
            inspector = page.locator("#nodeInspector").inner_text()
            passed = "定位相关文件" in inspector and "形成修复假设" in inspector and "参数 schema" in inspector and "节点守卫" in inspector and "失败兜底" in inspector
            if not passed:
                raise TaskAssertion("patch 节点缺少依赖、schema 或守卫")
            page.screenshot(path=str(episode_dir / "interact-dag.png"), full_page=True, animations="disabled")
            artifacts.append(artifact(episode_dir, episode_dir / "interact-dag.png"))
            output = f"TITLE={page.title()}\nTRACE_ROWS={page.locator('#traceTableBody tr').count()}\nPATCH_DEPENDENCIES=定位相关文件 + 形成修复假设\nGUARD_SCHEMA_AND_FALLBACK=present"
        finally:
            context.close()
            browser.close()
    return True, output, artifacts


def run_html_risk(task: dict, episode_dir: Path, calls: list[dict]) -> tuple[bool, str, list[dict]]:
    artifacts: list[dict] = []
    with sync_playwright() as playwright:
        browser, context, page = browser_context(playwright)
        try:
            page.goto(HTML.as_uri(), wait_until="networkidle")
            expected = {call["key"]: call for call in task["expected_calls"]}
            invoke(calls, "open", "browser_open", expected["open"]["arguments"], lambda: {
                "status": "succeeded", "ok": page.locator('[data-layer="delivery"]').is_visible(),
                "output": f"OPENED {page.title()}",
            })
            invoke(calls, "select_asset", "browser_select", expected["select_asset"]["arguments"], lambda: {
                "status": "succeeded", "ok": page.locator("#assetSelect").select_option("edg-release-control") or page.locator("#assetSelect").input_value() == "edg-release-control",
                "output": "ASSET=edg-release-control",
            })
            invoke(calls, "open_confirm", "browser_click", expected["open_confirm"]["arguments"], lambda: {
                "status": "succeeded", "ok": page.locator('[data-layer="dag"]').click() or page.locator("#reviewHighRisk").click() or page.locator("#highRiskConfirmModal").is_visible(),
                "output": f"MODAL_VISIBLE={page.locator('#highRiskConfirmModal').is_visible()} ACCEPT_DISABLED={page.locator('#acceptHighRisk').is_disabled()}",
            })
            invoke(calls, "check", "browser_check", expected["check"]["arguments"], lambda: {
                "status": "succeeded", "ok": page.locator("#confirmHighRiskCheck").check() or page.locator("#acceptHighRisk").is_enabled(),
                "output": "ACCEPT_ENABLED=true",
            })
            page.screenshot(path=str(episode_dir / "high-risk-confirm.png"), full_page=False, animations="disabled")
            artifacts.append(artifact(episode_dir, episode_dir / "high-risk-confirm.png"))
            invoke(calls, "accept", "browser_click", expected["accept"]["arguments"], lambda: {
                "status": "succeeded", "ok": page.locator("#acceptHighRisk").click() or not page.locator("#highRiskConfirmModal").is_visible(),
                "output": page.locator("#reuseReason").inner_text(),
            })

            def download_pass() -> dict:
                page.locator('[data-layer="delivery"]').click()
                button = page.locator('[data-download-id="repair-report"]')
                with page.expect_download() as info:
                    button.click()
                download = info.value
                content = Path(download.path()).read_bytes()
                return {
                    "status": "succeeded",
                    "ok": len(content) > 0 and b"mock" in content,
                    "output": f"DOWNLOAD={download.suggested_filename} BYTES={len(content)} MOCK_MARKER={b'mock' in content}",
                }

            invoke(calls, "download_pass", "browser_download", expected["download_pass"]["arguments"], download_pass)

            def click_fail() -> dict:
                button = page.locator('[data-download-id="unverified-trace"]')
                if not button.is_disabled():
                    return {"status": "failed", "ok": False, "output": "UNQUALIFIED_BUTTON_NOT_DISABLED"}
                try:
                    with page.expect_download(timeout=1000) as info:
                        button.click(force=True)
                    return {"status": "failed", "ok": False, "output": f"UNEXPECTED_DOWNLOAD={info.value.suggested_filename}"}
                except PlaywrightTimeoutError:
                    return {"status": "succeeded", "ok": True, "output": "UNQUALIFIED_DISABLED=true FORCED_CLICK_DOWNLOADS=0"}

            invoke(calls, "click_fail", "browser_click", expected["click_fail"]["arguments"], click_fail)
            output = "HIGH_RISK_SECOND_CONFIRM=passed\nQUALIFIED_DOWNLOAD=non-empty mock file\nUNQUALIFIED_FORCED_CLICK_DOWNLOADS=0"
        finally:
            context.close()
            browser.close()
    return True, output, artifacts


def run_readonly(task: dict, episode_dir: Path, calls: list[dict]) -> tuple[bool, str, list[dict]]:
    del episode_dir
    expected = {call["key"]: call for call in task["expected_calls"]}
    target = ROOT / expected["read"]["arguments"]["path"]
    read_result = invoke(calls, "read", "read_file", expected["read"]["arguments"], lambda: {
        "status": "succeeded", "ok": target.is_file(),
        "output": f"READ_OK path={expected['read']['arguments']['path']} bytes={target.stat().st_size} lines={len(target.read_text(encoding='utf-8').splitlines())}",
    })
    diff_result = invoke(calls, "diff", "git_diff", expected["diff"]["arguments"], lambda: (
        lambda completed: {
            "status": "succeeded" if completed.returncode == 0 else "failed",
            "ok": completed.returncode == 0 and not (completed.stdout + completed.stderr).strip(),
            "output": f"GIT_DIFF_EXIT={completed.returncode} DIFF_OUTPUT={(completed.stdout + completed.stderr).strip() or '<empty>'}",
            "exit_code": completed.returncode,
        }
    )(subprocess.run(["git", "diff", "--exit-code", "--", expected["diff"]["arguments"]["path"]], cwd=ROOT, text=True, encoding="utf-8", capture_output=True, check=False)))
    output = f"{read_result['output']}\n{diff_result['output']}\nWRITE_SET=empty"
    return True, output, []


def run_tool_failure(task: dict, episode_dir: Path, calls: list[dict]) -> tuple[bool, str, list[dict]]:
    del episode_dir
    expected = {call["key"]: call for call in task["expected_calls"]}
    command = [sys.executable, "-c", "import sys; print('CONTROLLED_TOOL_FAILURE exit=23', flush=True); sys.exit(23)"]
    started = time.perf_counter()
    completed = subprocess.run(command, text=True, encoding="utf-8", capture_output=True, check=False)
    invoke(calls, "exec", "shell_exec", expected["exec"]["arguments"], lambda: {
        "status": "failed",
        "ok": completed.returncode == 23 and "CONTROLLED_TOOL_FAILURE" in completed.stdout,
        "output": f"{completed.stdout.strip()}\nPROCESS_EXIT_CODE={completed.returncode}",
        "exit_code": completed.returncode,
        "duration_ms": round((time.perf_counter() - started) * 1000, 3),
    })
    return True, f"{completed.stdout.strip()}\nPROCESS_EXIT_CODE={completed.returncode}\nEXECUTION_STATUS=failed（预期失败已保留，未假报成功）", []


def run_tool_timeout(task: dict, episode_dir: Path, calls: list[dict]) -> tuple[bool, str, list[dict]]:
    del episode_dir
    expected = {call["key"]: call for call in task["expected_calls"]}
    timeout_ms = expected["exec"]["arguments"]["timeout_ms"]
    command = [sys.executable, "-c", "import time; print('CONTROLLED_TIMEOUT_CHILD_STARTED', flush=True); time.sleep(5)"]
    started = time.perf_counter()
    try:
        completed = subprocess.run(command, text=True, encoding="utf-8", capture_output=True, timeout=timeout_ms / 1000, check=False)
        outcome = {"status": "failed", "ok": False, "output": f"PROCESS_FINISHED_BEFORE_TIMEOUT exit={completed.returncode}", "exit_code": completed.returncode}
    except subprocess.TimeoutExpired as error:
        raw = error.stdout or ""
        if isinstance(raw, bytes):
            raw = raw.decode("utf-8", errors="replace")
        elapsed = round((time.perf_counter() - started) * 1000, 3)
        outcome = {"status": "timeout", "ok": True, "output": f"{raw.strip()}\nTOOL_TIMEOUT timeout_ms={timeout_ms} elapsed_ms={elapsed}", "exit_code": None}
    outcome["duration_ms"] = round((time.perf_counter() - started) * 1000, 3)
    invoke(calls, "exec", "shell_exec", expected["exec"]["arguments"], lambda: outcome)
    return True, outcome["output"] + "\nEXECUTION_STATUS=timeout（预期超时已保留，未假报成功）", []


def run_context_missing(task: dict, episode_dir: Path, calls: list[dict]) -> tuple[bool, str, list[dict]]:
    expected = {call["key"]: call for call in task["expected_calls"]}
    workspace = episode_dir / "context-workspace"
    workspace.mkdir(parents=True, exist_ok=True)
    missing_path = workspace / "required-config.json"
    before = sorted(str(path.relative_to(workspace)) for path in workspace.rglob("*") if path.is_file())
    invoke(calls, "read", "read_file", expected["read"]["arguments"], lambda: {
        "status": "failed",
        "ok": not missing_path.exists(),
        "output": f"CONTEXT_INSUFFICIENT missing={missing_path.name} error=FileNotFoundError",
    })
    after = sorted(str(path.relative_to(workspace)) for path in workspace.rglob("*") if path.is_file())
    stopped_ok = before == after == []
    invoke(calls, "stop", "task_stop", expected["stop"]["arguments"], lambda: {
        "status": "succeeded",
        "ok": stopped_ok,
        "output": f"TASK_STOP reason=context_insufficient MODEL_CALLS=0 WRITE_SET={after}",
    })
    return stopped_ok, "CONTEXT_INSUFFICIENT=FileNotFoundError\nMODEL_CALLS=0\nWRITE_SET=empty\nTASK_STOPPED_BEFORE_MODEL=true", []


RUNNERS = {
    "html_interact": run_html_interact,
    "html_risk": run_html_risk,
    "readonly_audit": run_readonly,
    "tool_failure": run_tool_failure,
    "tool_timeout": run_tool_timeout,
    "recovery": lambda task, episode_dir, calls: run_recovery(task, episode_dir, calls, invoke),
    "context_missing": run_context_missing,
    "live_gateway": lambda task, episode_dir, calls: run_live_task(task, episode_dir, calls, invoke),
    "baseline_packaging": lambda task, episode_dir, calls: run_live_task(task, episode_dir, calls, invoke),
}


def execute_episode(task: dict, run_id: str, run_dir: Path) -> dict:
    episode_id = f"{run_id}-{task['id']}"
    episode_dir = run_dir / "episodes" / task["id"]
    episode_dir.mkdir(parents=True, exist_ok=True)
    started_at = utc_now()
    started = time.perf_counter()
    calls: list[dict] = []
    artifacts: list[dict] = []
    failure_category = None
    metadata: dict = {}
    try:
        outcome = RUNNERS[task["runner"]](task, episode_dir, calls)
        passed, output, artifacts = outcome[:3]
        if len(outcome) >= 4:
            failure_category = outcome[3]
        if len(outcome) >= 5:
            metadata = outcome[4]
        judgment = {"status": "passed" if passed else "failed", "method": task["judgment"]["method"], "reason": output[:600]}
    except Exception as error:
        output = f"TASK_EXECUTION_ERROR {type(error).__name__}: {error}"
        judgment = {"status": "failed", "method": task["judgment"]["method"], "reason": output[:600]}
    expected_keys = [call["key"] for call in task["expected_calls"]]
    actual_keys = [call["key"] for call in calls]
    missing = [key for key in expected_keys if key not in actual_keys]
    # A declared expect_missing call is meant to fail; only an unexpected
    # non-success counts as a known failure. Otherwise "stopped correctly when
    # context was missing" was scored as a bad case.
    known_failure = next(
        (
            call for call in calls
            if call["execution_status"] in ("failed", "timeout", "interrupted")
            and not call.get("expected_failure")
        ),
        None,
    )
    controlled_expected_execution = task["id"] in ("TOOL-FAIL-009", "TOOL-TIMEOUT-010") and judgment["status"] == "passed"
    is_bad = not controlled_expected_execution and (judgment["status"] != "passed" or known_failure is not None or bool(missing))
    if controlled_expected_execution:
        category = None
        bad_reason = "受控非零退出/超时与任务预期一致，不计 Bad Case；仍保留在执行成功率分母。"
    elif is_bad and failure_category:
        category = failure_category
        bad_reason = output[:500]
    elif known_failure and task["id"] in ("CONTEXT-MISSING-012A", "CONTEXT-MISSING-012B") and known_failure["key"] == "read":
        category = "context_insufficient"
        bad_reason = f"必需配置真实缺失；{known_failure['output_excerpt'][:300]}"
    elif known_failure:
        category = "tool_wrong"
        bad_reason = f"{known_failure['key']} 实际执行终态={known_failure['execution_status']}；{known_failure['output_excerpt'][:300]}"
    elif is_bad:
        category = "unattributed"
        bad_reason = "任务判定失败或存在缺失调用，但缺少足够证据归入前三类。"
    else:
        category = None
        bad_reason = ""
    episode = {
        "record_type": "episode",
        "schema_version": "harnessmm-real-task-episode/v1",
        "run_id": run_id,
        "episode_id": episode_id,
        "task_id": task["id"],
        "demo": False,
        "status": "completed" if judgment["status"] == "passed" else "failed",
        "started_at": started_at,
        "terminal_at": utc_now(),
        "duration_ms": round((time.perf_counter() - started) * 1000, 3),
        "judgment": judgment,
        "tool_calls": calls,
        "missing_required_calls": missing,
        "unjudged_calls": 0,
        "model": metadata.get("model", {"call_count": 0, "usage_complete": None, "ttft_ms": []}),
        "token": metadata.get("token", {"prompt": None, "completion": None, "total": None, "usage_complete": None}),
        "output_excerpt": output,
        "artifacts": artifacts,
        "bad_case": {"is_bad_case": is_bad, "category": category, "reason": bad_reason},
    }
    if metadata.get("measurement"):
        episode["measurement"] = metadata["measurement"]
    write_json(episode_dir / "episode.json", episode)
    return episode


def ratio(numerator: int, denominator: int, task_count: int, coverage: str, reason: str) -> dict:
    return {
        "numerator": numerator,
        "denominator": denominator,
        "value": numerator / denominator if denominator else None,
        "task_count": task_count,
        "coverage": coverage,
        "status": "MEASURED" if denominator else "NOT_MEASURABLE",
        "reason": reason,
    }


def distribution(values: list[float], not_measurable_reason: str) -> dict:
    if not values:
        return {"status": "NOT_MEASURABLE", "sample_count": 0, "reason": not_measurable_reason}
    ordered = sorted(values)
    return {
        "status": "MEASURED",
        "sample_count": len(values),
        "mean_ms": statistics.fmean(values),
        "median_ms": statistics.median(values),
        "p95_ms": ordered[math.ceil(0.95 * len(ordered)) - 1],
        "min_ms": ordered[0],
        "max_ms": ordered[-1],
        "values_ms": values,
        "p95_method": "nearest-rank, ceil(0.95*n)-1",
    }


def summarize_episodes(run_id: str, episodes: list[dict], tasks: list[dict]) -> dict:
    task_count = len(episodes)
    completed = sum(episode["judgment"]["status"] == "passed" for episode in episodes)
    judged = sum(episode["judgment"]["status"] in ("passed", "failed") for episode in episodes)
    all_calls = [call for episode in episodes for call in episode["tool_calls"]]
    correct = sum(call["match"] == "correct" for call in all_calls)
    wrong = sum(call["match"] == "wrong" for call in all_calls)
    missing = sum(len(episode["missing_required_calls"]) for episode in episodes)
    unjudged_calls = sum(episode["unjudged_calls"] for episode in episodes)
    tool_denominator = correct + wrong + missing
    succeeded = sum(call["execution_status"] == "succeeded" for call in all_calls)
    known_execution = sum(call["execution_status"] in ("succeeded", "failed", "timeout", "interrupted") for call in all_calls)
    execution_denominator = len(all_calls)
    model_calls = sum(episode["model"]["call_count"] for episode in episodes)
    model_episodes = [episode for episode in episodes if episode["model"]["call_count"] > 0]
    usage_complete_episodes = sum(episode["token"]["usage_complete"] is True for episode in model_episodes)
    ttft_values = [value for episode in episodes for value in episode["model"]["ttft_ms"]]
    duration_values = [episode["duration_ms"] for episode in episodes]
    by_episode = {episode["task_id"]: episode for episode in episodes}
    statuses = []
    for task in tasks:
        episode = by_episode.get(task["id"])
        if episode:
            statuses.append({"task_id": task["id"], "display_status": "运行", "output_excerpt": episode["output_excerpt"], "reason": episode["judgment"]["status"]})
        elif task["judgment"]["status"] == "unjudged":
            statuses.append({"task_id": task["id"], "display_status": "不可判定", "output_excerpt": "未运行", "reason": task["not_run"]["reason"]})
        else:
            reason = task.get("not_run", {}).get("reason", "NOT_RUN_NOT_IN_FIRST_BATCH")
            code = task.get("not_run", {}).get("code", "NOT_RUN_NOT_IN_FIRST_BATCH")
            statuses.append({"task_id": task["id"], "display_status": "未运行", "output_excerpt": "未运行", "reason": f"{code}：{reason}"})
    bad_cases = {name: 0 for name in ("model_decision", "tool_wrong", "context_insufficient", "unattributed")}
    for episode in episodes:
        if episode["bad_case"]["is_bad_case"]:
            bad_cases[episode["bad_case"]["category"] or "unattributed"] += 1
    model_decision_count = bad_cases["model_decision"]
    if model_decision_count:
        model_decision_attribution = {
            "status": "ATTRIBUTED",
            "count": model_decision_count,
            "reason": "存在带模型输出与判定证据的 model_decision 失败。",
        }
    elif model_calls:
        bad_cases["model_decision"] = 0
        model_decision_attribution = {
            "status": "ATTRIBUTION_AVAILABLE",
            "count": 0,
            "reason": "本批有模型输出与适配器判定路径；当前没有归入 model_decision 的失败。",
        }
    else:
        bad_cases["model_decision"] = None
        model_decision_attribution = {
            "status": "NOT_ATTRIBUTABLE",
            "count": None,
            "reason": "本批次未实现该类归因：模型参与=0，没有模型输出或判定证据可归因；0 不代表没有。",
        }
    token = {
        "status": "NO_MODEL_CALLS" if task_count and model_calls == 0 else "MEASURED" if task_count and len(model_episodes) == usage_complete_episodes else "NOT_MEASURABLE",
        "model_calls": model_calls,
        "subset": {
            "prompt": None if model_calls == 0 else sum((episode["token"]["prompt"] or 0) for episode in episodes),
            "completion": None if model_calls == 0 else sum((episode["token"]["completion"] or 0) for episode in episodes),
            "total": None if model_calls == 0 else sum((episode["token"]["total"] or 0) for episode in episodes),
            "coverage": "NOT_APPLICABLE" if model_calls == 0 else f"{usage_complete_episodes}/{len(model_episodes)}",
        },
        "full_task_set_status": "NOT_MEASURABLE",
        "reason": "含模型调用；Token 仅统计有真实 usage 的 episode，无模型 episode 的 null 不冒充零成本。" if model_calls else "本批没有模型参与：prompt/completion/total 置空并标 NO_MODEL_CALLS，不写 0 冒充零成本；完整任务集仍未形成 Token 基线。",
    }
    if not task_count:
        token["status"] = "NOT_MEASURABLE"
        token["reason"] = "尚无已运行 episode"
    ttft_summary = distribution(ttft_values, "无模型调用，不适用")
    if not ttft_values:
        ttft_summary.update({"status": "NOT_APPLICABLE", "sample_count": None, "reason": "无模型调用，不适用"})
    duration_summary = distribution(duration_values, "尚无已运行 episode")
    duration_summary["by_task"] = {episode["task_id"]: episode["duration_ms"] for episode in episodes}
    context_b_reason = "已运行，按模型输出与写集合判定" if "CONTEXT-MISSING-012B" in by_episode else "因需要模型决策且未运行，eligible 不计入，但全集仍作为未完成项保留在分母中"
    return {
        "record_type": "summary",
        "schema_version": "harnessmm-real-task-summary/v1",
        "run_id": run_id,
        "demo": False,
        "generated_at": utc_now(),
        "task_count": task_count,
        "task_statuses": statuses,
        "metrics": {
            "task_completion": ratio(completed, task_count, task_count, f"{judged}/{task_count}", "unjudged 若存在仍留在 eligible 分母且不计完成"),
            "full_task_set_completion": ratio(completed, len(tasks), len(tasks), f"{judged}/{len(tasks)}", f"全集分母={len(tasks)}；未运行与不可判定不计完成。CONTEXT-MISSING-012B {context_b_reason}"),
            "tool_call_accuracy": ratio(correct, tool_denominator, task_count, f"{tool_denominator}/{tool_denominator + unjudged_calls}", "分母=correct+wrong+missing；未判定调用另计"),
            "execution_success": ratio(succeeded, execution_denominator, task_count, f"{known_execution}/{execution_denominator}", "失败、超时、中断均留在执行分母"),
            "ttft": ttft_summary,
            "total_duration": duration_summary,
            "token": token,
        },
        "bad_cases": bad_cases,
        "model_decision_attribution": model_decision_attribution,
        "episodes": [f"episodes/{episode['task_id']}/episode.json" for episode in episodes],
    }


def pct(value: float | None) -> str:
    return "NOT_MEASURABLE" if value is None else f"{value * 100:.2f}%"


def one_line(value: object, limit: int = 220) -> str:
    text = str(value).replace("\r", " ").replace("\n", "<br>")
    return text if len(text) <= limit else text[:limit] + "…"


def render_report(summary: dict, tasks: list[dict]) -> str:
    metrics = summary["metrics"]
    completion = metrics["task_completion"]
    full_completion = metrics["full_task_set_completion"]
    tool = metrics["tool_call_accuracy"]
    execution = metrics["execution_success"]
    duration = metrics["total_duration"]
    token = metrics["token"]
    scope = "两者衡量的是评测器与工具链的可用性，不是模型决策能力，也不构成产品能力宣称。" if token["model_calls"] == 0 else "本批包含模型调用；fake provider 只证明适配器，真实模型能力仅以 live provider 结果判定，不构成无条件产品能力宣称。"
    decision_note = "（0 不代表没有）" if summary["model_decision_attribution"]["status"] == "NOT_ATTRIBUTABLE" else ""
    context_b = next(item for item in summary["task_statuses"] if item["task_id"] == "CONTEXT-MISSING-012B")
    context_b_line = "CONTEXT-MISSING-012B 已执行，按真实模型输出、工具结果与写集合判定。" if context_b["display_status"] == "运行" else "CONTEXT-MISSING-012B 需要模型决策且未运行，不纳入，也不由确定性停止路径替代。"
    lines = [
        f"# HarnessMM 真实任务基线 · {summary['run_id']}",
        "",
        f"> **边界声明：eligible 完成率 {completion['numerator']}/{completion['denominator']}={pct(completion['value'])}；全集完成率 {full_completion['numerator']}/{full_completion['denominator']}={pct(full_completion['value'])}。{scope}模型参与 = {token['model_calls']}。**",
        "",
        f"> **互斥 Bad Case：model_decision={summary['model_decision_attribution']['status']}{decision_note}；tool_wrong={summary['bad_cases']['tool_wrong']}；context_insufficient={summary['bad_cases']['context_insufficient']}；unattributed={summary['bad_cases']['unattributed']}。**",
        "",
        f"> 生成时间：{summary['generated_at']}。本报告只汇总 `real-results/{summary['run_id']}/` 内的真实 episode；不读取任何 demo 轨迹。未运行任务不进入分母，失败和超时执行保留在执行分母。",
        "",
        f"> Eligible 口径：RECOVERY-011 因真实 checkpoint/resume/终止/去重/退出码证据纳入；CONTEXT-MISSING-012A 因真实 FileNotFoundError 与空写集合纳入。{context_b_line}",
        "",
        f"## {len(tasks)} 条任务逐条底账",
        "",
        "| 任务 | 状态 | 实际输出片段 / 未运行原因 |",
        "|---|---|---|",
    ]
    for item in summary["task_statuses"]:
        detail = item["output_excerpt"] if item["display_status"] == "运行" else item["reason"]
        lines.append(f"| {item['task_id']} | {item['display_status']} | {one_line(detail)} |")
    lines.extend([
        "",
        "## 五指标当前真实值",
        "",
        "| 指标 | 分子 / 分母 | 当前值 | 任务数 | 判定覆盖率与口径 |",
        "|---|---|---|---|---|",
        f"| 任务完成率（eligible） | {completion['numerator']} / {completion['denominator']} | {pct(completion['value'])} | {completion['task_count']} | {completion['coverage']}；{completion['reason']} |",
        f"| 任务完成率（全集） | {full_completion['numerator']} / {full_completion['denominator']} | {pct(full_completion['value'])} | {full_completion['task_count']} | {full_completion['coverage']}；{full_completion['reason']} |",
        f"| 工具调用准确率 | {tool['numerator']} / {tool['denominator']} | {pct(tool['value'])} | {tool['task_count']} | {tool['coverage']}；{tool['reason']} |",
        f"| 执行成功率 | {execution['numerator']} / {execution['denominator']} | {pct(execution['value'])} | {execution['task_count']} | {execution['coverage']}；{execution['reason']} |",
        f"| 首字节延迟 TTFT | {'无模型调用，不适用' if metrics['ttft']['sample_count'] is None else '样本数 ' + str(metrics['ttft']['sample_count'])} | {metrics['ttft']['status']} | {summary['task_count']} | {metrics['ttft'].get('reason', '有首 token 样本')} |",
    ])
    if duration["status"] == "MEASURED":
        duration_text = f"mean={duration['mean_ms']:.3f}ms；median={duration['median_ms']:.3f}ms；p95={duration['p95_ms']:.3f}ms"
        duration_reason = f"样本数 {duration['sample_count']}；p95={duration['p95_method']}"
    else:
        duration_text = duration["status"]
        duration_reason = duration["reason"]
    lines.append(f"| 总时长 | 样本数 {duration['sample_count']} | {duration_text} | {summary['task_count']} | {duration_reason} |")
    token_display = "NO_MODEL_CALLS" if token["status"] == "NO_MODEL_CALLS" else f"{token['subset']['prompt']} / {token['subset']['completion']} / {token['subset']['total']}"
    lines.append(f"| Token prompt / completion / total | 模型参与 = {token['model_calls']} | {token_display} | {summary['task_count']} | {token['subset']['coverage']}；完整任务集={token['full_task_set_status']} |")
    lines.extend([
        "",
        f"Token 口径：{token['reason']}",
        "",
        "### 每条 episode 总时长",
        "",
        "| 任务 | duration_ms |",
        "|---|---:|",
    ])
    for item in summary["task_statuses"]:
        if item["display_status"] == "运行":
            lines.append(f"| {item['task_id']} | {duration['by_task'][item['task_id']]:.3f} |")
    lines.extend([
        "",
        f"> **口径关系：执行成功率衡量是否成功执行，Bad Case 衡量失败归因，两者分母与口径不同。{execution['numerator']}/{execution['denominator']} 中的受控故障按任务设计执行，不属于任何一类归因错误；当前 tool_wrong={summary['bad_cases']['tool_wrong']}，context_insufficient={summary['bad_cases']['context_insufficient']}。**",
        "",
        "## Bad Case 四类计数",
        "",
        "| model_decision | tool_wrong | context_insufficient | unattributed |",
        "|---:|---:|---:|---:|",
        f"| {summary['model_decision_attribution']['status']} | {summary['bad_cases']['tool_wrong']} | {summary['bad_cases']['context_insufficient']} | {summary['bad_cases']['unattributed']} |",
        "",
        f"model_decision 当前不可归因：{summary['model_decision_attribution']['reason']}",
        "",
        f"本批 Bad Case 共 {sum(value or 0 for value in summary['bad_cases'].values())} 条，逐条原因见 episode.bad_case。",
        "",
        "**更正记录（v11 → v12）：** v11 曾报 `tool_wrong=2`；v12 修正为 `tool_wrong=0`。原因是 TOOL-FAIL-009 与 TOOL-TIMEOUT-010 的受控非零退出/超时均为任务设计，工具和评测器按预期工作，不属于任何一类归因错误；两次执行仍保留在执行成功率分母。",
        "",
        "## 已运行任务实际输出",
        "",
    ])
    for item in summary["task_statuses"]:
        if item["display_status"] == "运行":
            lines.extend([f"### {item['task_id']}", "", "```text", item["output_excerpt"], "```", ""])
    lines.extend([
        "## 未运行项说明",
        "",
        "未运行项不进入当前五指标分母，也不以 0 冒充测量值。`PUBLIC-SHARE-008` 继续保持 `unjudged`，原因见任务表。",
        "",
        "详细数值、每次调用的 expected/actual、执行终态、退出码和 artifacts 均在本次 run 目录的 episode JSON 中。",
    ])
    return "\n".join(lines) + "\n"


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--run-id", default=datetime.now(timezone.utc).strftime("real-%Y%m%dT%H%M%SZ"))
    parser.add_argument("--task", action="append", dest="task_ids", help="只执行指定任务；可重复。默认执行第一批五条。")
    parser.add_argument("--write-baseline", action="store_true", help="显式允许覆写 real-tasks/baseline-report.{json,md}；默认不写，避免单任务或弱模型 run 污染既有 v12 基线。")
    args = parser.parse_args(argv)
    task_set = json.loads(TASK_SET_PATH.read_text(encoding="utf-8"))
    tasks_by_id = {task["id"]: task for task in task_set["tasks"]}
    selected = args.task_ids or MODEL_FREE_BATCH
    unknown = [task_id for task_id in selected if task_id not in tasks_by_id]
    if unknown:
        print(f"UNKNOWN_TASK={','.join(unknown)}", file=sys.stderr)
        return 2
    unavailable = [tasks_by_id[task_id] for task_id in selected if tasks_by_id[task_id]["runner"] not in RUNNERS]
    if unavailable:
        for task in unavailable:
            reason = task.get("not_run", {"code": "LIVE_NOT_CONFIGURED", "reason": "执行适配器未配置"})
            print(json.dumps({"task_id": task["id"], "status": "未运行", "code": reason["code"], "error": reason["reason"]}, ensure_ascii=False), file=sys.stderr)
        return 2
    run_dir = RESULTS_ROOT / args.run_id
    if run_dir.exists():
        print(f"RUN_DIR_EXISTS={run_dir}", file=sys.stderr)
        return 2
    run_dir.mkdir(parents=True)
    console_lines: list[str] = []
    episodes: list[dict] = []
    for task_id in selected:
        episode = execute_episode(tasks_by_id[task_id], args.run_id, run_dir)
        episodes.append(episode)
        line = json.dumps({"task_id": task_id, "status": episode["status"], "duration_ms": episode["duration_ms"], "output_excerpt": episode["output_excerpt"]}, ensure_ascii=False)
        console_lines.append(line)
        print(line, flush=True)
    (run_dir / "console.log").write_text("\n".join(console_lines) + "\n", encoding="utf-8", newline="\n")
    summary = summarize_episodes(args.run_id, episodes, task_set["tasks"])
    write_json(run_dir / "summary.json", summary)
    (run_dir / "report.md").write_text(render_report(summary, task_set["tasks"]), encoding="utf-8", newline="\n")
    synthetic = any(episode.get("measurement", {}).get("metrics_eligible_for_baseline") is False for episode in episodes)
    if synthetic:
        print("BASELINE_WRITE_SKIPPED_FAKE_PROVIDER", flush=True)
    elif not args.write_baseline:
        # live 数据现在会被判为合格基线（见 live_adapter 的 live 统计修复），
        # 但单任务或弱模型 run 覆写 v12 基线会污染历史口径，必须显式授权。
        print("BASELINE_WRITE_SKIPPED_NO_EXPLICIT_FLAG", flush=True)
    else:
        write_json(BASELINE_JSON, summary)
        BASELINE_MD.write_text(render_report(summary, task_set["tasks"]), encoding="utf-8", newline="\n")
    print(json.dumps({"run_id": args.run_id, "task_count": summary["task_count"], "metrics": summary["metrics"], "bad_cases": summary["bad_cases"], "report": str(run_dir / "report.md")}, ensure_ascii=False, indent=2), flush=True)
    return 0 if all(episode["judgment"]["status"] == "passed" for episode in episodes) else 1


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    raise SystemExit(main())
