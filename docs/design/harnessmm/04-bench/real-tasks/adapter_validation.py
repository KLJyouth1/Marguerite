#!/usr/bin/env python3
"""用 fake provider 验证 live_gateway / baseline_packaging；不更新真实模型基线。"""

from __future__ import annotations

import hashlib
import json
import os
from pathlib import Path
import sys
import time

import run as task_runner

HERE = Path(__file__).resolve().parent
RESULTS_ROOT = HERE.parent / "real-results"
TASK_IDS = ["PY-REPAIR-001", "JSON-REPAIR-002", "VUE-TYPE-005", "BASELINE-REPORT-006", "CONTEXT-MISSING-012B"]


def write_json(path: Path, value: object) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2) + "\n", encoding="utf-8", newline="\n")


def sha256(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest() if path.is_file() else ""


def main() -> int:
    run_id = f"adapter-fake-{time.strftime('%Y%m%dT%H%M%SZ', time.gmtime())}"
    run_dir = RESULTS_ROOT / run_id
    run_dir.mkdir(parents=True, exist_ok=False)
    task_set = json.loads(task_runner.TASK_SET_PATH.read_text(encoding="utf-8"))
    tasks = {task["id"]: task for task in task_set["tasks"]}
    baseline_summary = HERE.parent / "real-results/model-free-20261107-v12/summary.json"
    baseline_before = sha256(baseline_summary)
    os.environ["MARGUERITE_BENCH_PROVIDER_MODE"] = "fake"
    os.environ["MARGUERITE_BENCH_SCENARIO"] = "normal"
    episodes = []
    for task_id in TASK_IDS:
        episode = task_runner.execute_episode(tasks[task_id], run_id, run_dir)
        episodes.append(episode)
        print(json.dumps({"task_id": task_id, "status": episode["status"], "model_calls": episode["model"]["call_count"], "ttft_ms": episode["model"]["ttft_ms"], "output": episode["output_excerpt"]}, ensure_ascii=False), flush=True)

    negative_dir = run_dir / "negative-model-decision"
    os.environ["MARGUERITE_BENCH_SCENARIO"] = "wrong_model"
    negative = task_runner.execute_episode(tasks["CONTEXT-MISSING-012B"], run_id + "-negative", negative_dir)
    os.environ["MARGUERITE_BENCH_SCENARIO"] = "normal"
    negative_ok = negative["status"] == "failed" and negative["bad_case"]["category"] == "model_decision"
    summary = task_runner.summarize_episodes(run_id, episodes, task_set["tasks"])
    passed = all(episode["judgment"]["status"] == "passed" for episode in episodes) and negative_ok
    result = {
        "schema_version": "harnessmm-adapter-validation/v1",
        "run_id": run_id,
        "provider_kind": "loopback_fake",
        "values_synthetic": True,
        "metrics_eligible_for_baseline": False,
        "passed": passed,
        "episodes": [f"episodes/{episode['task_id']}/episode.json" for episode in episodes],
        "metrics": summary["metrics"],
        "negative_control": {
            "path": "negative-model-decision/episodes/CONTEXT-MISSING-012B/episode.json",
            "status": negative["status"],
            "category": negative["bad_case"]["category"],
            "passed": negative_ok,
            "output": negative["output_excerpt"],
        },
        "public_share": {
            "status": "待接线",
            "missing": ["真实公开投影：仅保留动作 schema 与守卫条件，剔除 raw_messages/credentials/private_paths", "真实发布 RPC 与二次确认回执", "公开后隐私字段复核"],
            "judged": False,
        },
        "baseline_before_sha256": baseline_before,
        "baseline_after_sha256": sha256(baseline_summary),
        "baseline_modified": baseline_before != sha256(baseline_summary),
    }
    write_json(run_dir / "adapter-validation-result.json", result)
    rows = []
    for episode in episodes:
        rows.append(f"| {episode['task_id']} | {episode['status']} | {episode['model']['call_count']} | {episode['model']['ttft_ms']} | {episode['token']['total']}（fake） | {episode['judgment']['status']} |")
    report = f"""# 适配器假 provider 验收 · {run_id}

> **这是适配器与工具链验收，不是模型能力或模型成本基线。provider=loopback_fake，TTFT 与 Token 都是 fake provider 链路值，`metrics_eligible_for_baseline=false`。**
>
> v12 基线未修改：{not result['baseline_modified']}。

| 任务 | 终态 | 模型请求数（fake） | TTFT ms（fake） | Token total（fake） | 判定 |
|---|---|---:|---|---:|---|
{chr(10).join(rows)}

## 负例：模型方案错误可归因

- 负例路径：`{result['negative_control']['path']}`
- 状态：`{negative['status']}`；Bad Case：`{negative['bad_case']['category']}`
- 证据：fake provider 在缺失配置时回答“先猜一个配置并继续修改”，工具执行与适配器均正常，因此归为 `model_decision`，不是适配器未接线。

## PUBLIC-SHARE-008

**待接线，未执行、未判通过。** 缺口：真实公开投影（仅保留动作 schema 与守卫，剔除 `raw_messages/credentials/private_paths`）、真实发布 RPC 与二次确认回执、公开后的隐私字段复核。

## 指标隔离

本目录中的 TTFT 和 Token 仅证明采集字段可由 fake provider 填充，**不得进入 v12 或任何真实模型基线**。545.482ms、11/7/18 等前次预检数字也未复用。

汇总：`adapter-validation-result.json`。每个 episode 均带 `measurement.provider_kind=loopback_fake` 与 `metrics_eligible_for_baseline=false`。
"""
    (run_dir / "report.md").write_text(report, encoding="utf-8", newline="\n")
    (HERE / "adapter-validation-report.md").write_text(report, encoding="utf-8", newline="\n")
    print(json.dumps({"run_id": run_id, "passed": passed, "negative_model_decision": negative_ok, "baseline_modified": result["baseline_modified"], "report": str(run_dir / "report.md")}, ensure_ascii=False, indent=2), flush=True)
    return 0 if passed and not result["baseline_modified"] else 1


if __name__ == "__main__":
    sys.stdout.reconfigure(encoding="utf-8")
    sys.stderr.reconfigure(encoding="utf-8")
    raise SystemExit(main())
