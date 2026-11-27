#!/usr/bin/env python3
"""Emit the complete per-task raw table and mechanical aggregates."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import statistics

BENCH = Path(__file__).resolve().parent


def read_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def fmt(value, digits=3):
    if value is None:
        return "未测"
    if isinstance(value, float):
        return f"{value:.{digits}f}"
    if value is True:
        return "是"
    if value is False:
        return "否"
    return str(value)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("run_id")
    args = parser.parse_args()
    run_root = BENCH / "runs" / args.run_id
    rows = []
    for side in ["dsh", "marguerite"]:
        for task_path in sorted((BENCH / "tasks").glob("*.json")):
            task_id = task_path.stem
            path = run_root / side / task_id / "result.json"
            if path.is_file():
                row = read_json(path)
            else:
                row = {"task_id": task_id, "side": side, "success": False, "unverified": "未执行或 runner 未产出 result.json"}
            rows.append(row)
    lines = [
        "| 任务 | 侧 | 成功 | 步数 | 工具调用 | 输入 token | 输出 token | 总 token | 墙钟秒 | 人工干预 | 工具失败 | 自恢复次数 | 第几次放弃 | 缓存命中率 | 产物可用 | 退出码 | 日志 |",
        "|---|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---|",
    ]
    for row in rows:
        log = row.get("logs", {}).get("task_root", str(run_root / row["side"] / row["task_id"]))
        cache = row.get("cache_hit_rate")
        lines.append("| {task} | {side} | {success} | {steps} | {tools} | {inp} | {out} | {total} | {wall} | {human} | {failures} | {recoveries} | {gave_up} | {cache} | {ready} | {exit} | {log} |".format(
            task=row["task_id"], side=row["side"], success=fmt(row.get("success")), steps=fmt(row.get("steps")), tools=fmt(row.get("tool_calls")),
            inp=fmt(row.get("input_tokens")), out=fmt(row.get("output_tokens")), total=fmt(row.get("total_tokens")), wall=fmt(row.get("wall_seconds")),
            human=fmt(row.get("human_interventions", 0)), failures=fmt(row.get("tool_failures")), recoveries=fmt(row.get("recovery_count")),
            gave_up=fmt(row.get("gave_up_after")), cache=f"{cache * 100:.2f}%" if isinstance(cache, (int, float)) else "未测",
            ready=fmt(row.get("artifact_ready")), exit=fmt(row.get("exit_code")), log=log,
        ))
    aggregates = {}
    for side in ["dsh", "marguerite"]:
        subset = [row for row in rows if row["side"] == side]
        walls = [row["wall_seconds"] for row in subset if isinstance(row.get("wall_seconds"), (int, float))]
        aggregates[side] = {
            "tasks": len(subset),
            "successes": sum(row.get("success") is True for row in subset),
            "artifact_ready": sum(row.get("artifact_ready") is True for row in subset),
            "total_tool_calls": sum(row.get("tool_calls", 0) or 0 for row in subset),
            "total_tokens": sum(row.get("total_tokens", 0) or 0 for row in subset),
            "human_interventions": sum(row.get("human_interventions", 0) or 0 for row in subset),
            "median_wall_seconds": statistics.median(walls) if walls else None,
            "unverified": [row["task_id"] for row in subset if row.get("unverified") or (not row.get("model_requests") and not row.get("phases"))],
        }
    (run_root / "raw-table.md").write_text("\n".join(lines) + "\n", encoding="utf-8")
    (run_root / "summary.json").write_text(json.dumps(aggregates, ensure_ascii=False, indent=2), encoding="utf-8")
    print("\n".join(lines))
    print("SUMMARY=" + json.dumps(aggregates, ensure_ascii=False))


if __name__ == "__main__":
    main()
