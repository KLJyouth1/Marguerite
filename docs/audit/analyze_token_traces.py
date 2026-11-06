#!/usr/bin/env python3
"""只读分析 Marguerite JSONL trace；provider token 与工具归因严格分栏。"""

from __future__ import annotations

import argparse
import collections
import hashlib
import json
import sqlite3
from pathlib import Path

USAGE = "session.event.usage"
PROGRESS = "session.event.progress"
TOOL_PHASES = {"tool_call", "tool_result"}

CATEGORY = {
    "read_file": "read",
    "list_dir": "read",
    "find_files": "read",
    "glob_file_search": "read",
    "grep": "read",
    "codebase_search": "read",
    "code_intel": "read",
    "count_lines": "read",
    "file_info": "read",
    "json_query": "read",
    "read_env": "read",
    "diff": "read",
    "git_status": "read",
    "git_diff": "read",
    "git_log": "read",
    "tool_output_retrieve": "read",
    "write_file": "write",
    "edit_file": "write",
    "apply_patch": "write",
    "str_replace_editor": "write",
    "make_dir": "write",
    "copy_file": "write",
    "move_file": "write",
    "shell_exec": "shell",
    "code_exec": "shell",
    "terminal": "shell",
    "web_fetch": "network",
    "http_request": "network",
    "browser": "network",
    "web_search": "search",
    "web_research": "search",
    "search": "search",
    "kb_search": "search",
    "memory_search": "search",
    "reuse_search": "search",
}


def load_rows(path: Path):
    with path.open("r", encoding="utf-8-sig") as handle:
        for lineno, line in enumerate(handle, 1):
            if not line.strip():
                continue
            row = json.loads(line)
            value = row.get("value")
            if not isinstance(value, dict):
                continue
            yield lineno, row, value


def usage_events(path: Path):
    result = []
    for lineno, row, value in load_rows(path):
        if value.get("event") != USAGE:
            continue
        payload = value.get("payload") or {}
        meta = value.get("meta") or {}
        prompt = int(payload.get("prompt_tokens") or 0)
        completion = int(payload.get("completion_tokens") or 0)
        result.append({
            "file": path.name,
            "line": lineno,
            "at": row.get("at"),
            "trace_id": meta.get("trace_id"),
            "session": meta.get("session"),
            "model": payload.get("model"),
            "prompt": prompt,
            "completion": completion,
            "total": int(payload.get("total_tokens") or prompt + completion),
            "cache_read": int(payload.get("cache_read_tokens") or 0),
            "cache_creation": int(payload.get("cache_creation_tokens") or 0),
        })
    return result


def token_sum(rows):
    return {
        "calls": len(rows),
        "prompt": sum(row["prompt"] for row in rows),
        "completion": sum(row["completion"] for row in rows),
        "total": sum(row["total"] for row in rows),
        "cache_read": sum(row["cache_read"] for row in rows),
        "cache_creation": sum(row["cache_creation"] for row in rows),
    }


def progress_events(path: Path):
    result = []
    for lineno, row, value in load_rows(path):
        if value.get("event") != PROGRESS:
            continue
        payload = value.get("payload") or {}
        phase = payload.get("phase")
        if phase not in TOOL_PHASES | {"member_thinking", "member_completed"}:
            continue
        result.append({
            "line": lineno,
            "at": row.get("at"),
            "phase": phase,
            "member": payload.get("memberId"),
            "role": payload.get("role"),
            "round": payload.get("round"),
            "tool": payload.get("tool"),
            "args_preview": payload.get("argsPreview"),
            "output_preview": payload.get("outputPreview"),
            "ok": payload.get("ok"),
        })
    return result


def response_anchors(path: Path):
    """把子代理进度帧按响应分组；usage 只能按后续首个响应锚点 FIFO 归因。"""
    rows = []
    for row in load_rows(path):
        lineno, raw, value = row
        if value.get("event") == USAGE:
            payload = value.get("payload") or {}
            meta = value.get("meta") or {}
            prompt = int(payload.get("prompt_tokens") or 0)
            completion = int(payload.get("completion_tokens") or 0)
            rows.append(("usage", lineno, {
                "line": lineno,
                "at": raw.get("at"),
                "trace_id": meta.get("trace_id"),
                "model": payload.get("model"),
                "prompt": prompt,
                "completion": completion,
                "total": int(payload.get("total_tokens") or prompt + completion),
                "cache_read": int(payload.get("cache_read_tokens") or 0),
                "cache_creation": int(payload.get("cache_creation_tokens") or 0),
            }))
        elif value.get("event") == PROGRESS:
            payload = value.get("payload") or {}
            phase = payload.get("phase")
            if phase in TOOL_PHASES | {"member_thinking", "member_completed"}:
                rows.append(("progress", lineno, {
                    "line": lineno,
                    "phase": phase,
                    "member": payload.get("memberId"),
                    "role": payload.get("role"),
                    "round": payload.get("round"),
                    "tool": payload.get("tool"),
                    "args_preview": payload.get("argsPreview"),
                    "output_preview": payload.get("outputPreview"),
                    "ok": payload.get("ok"),
                }))

    usages = []
    responses = []
    current = {}
    member_rounds = collections.defaultdict(int)

    def new_response(member, usage, line):
        member_rounds[member] += 1
        response = {
            "member": member,
            "member_round": member_rounds[member],
            "anchor_line": line,
            "usage": usage,
            "progress": [],
        }
        responses.append(response)
        current[member] = response
        return response

    for kind, lineno, item in rows:
        if kind == "usage":
            usages.append(item)
            continue
        member = item["member"]
        if not member:
            continue
        phase = item["phase"]
        response = current.get(member)
        is_new = False
        if phase == "member_thinking":
            is_new = True
        elif phase == "tool_call":
            if response is None:
                is_new = True
            else:
                calls = sum(p["phase"] == "tool_call" for p in response["progress"])
                results = sum(p["phase"] == "tool_result" for p in response["progress"])
                is_new = calls > 0 and results >= calls
        elif phase == "member_completed" and response is None and usages:
            is_new = True

        if is_new:
            usage = usages.pop(0) if usages else None
            response = new_response(member, usage, lineno)
        if response is None:
            response = new_response(member, None, lineno)
        response["progress"].append(item)

    return responses, usages


def tool_category(name):
    return CATEGORY.get(name or "", "other")


def response_tools(response):
    return [p["tool"] for p in response["progress"] if p["phase"] == "tool_call"]


def response_category(response):
    categories = sorted({tool_category(tool) for tool in response_tools(response)})
    if not categories:
        return "none"
    return categories[0] if len(categories) == 1 else "mixed"


def detail_analysis(path: Path):
    responses, unassigned = response_anchors(path)
    by_member = collections.defaultdict(list)
    for response in responses:
        by_member[response["member"]].append(response)

    steps = []
    global_prompt = global_completion = global_total = 0
    for response in responses:
        usage = response["usage"]
        if usage is None:
            continue
        member_steps = by_member[response["member"]]
        index = member_steps.index(response)
        previous = member_steps[index - 1] if index else None
        previous_usage = previous["usage"] if previous else None
        delta = usage["prompt"] - previous_usage["prompt"] if previous_usage else None
        if delta is None:
            assistant_replay = tool_residual = drift = None
        else:
            assistant_replay = min(previous_usage["completion"], max(delta, 0))
            tool_residual = max(delta - previous_usage["completion"], 0)
            drift = delta - assistant_replay - tool_residual
        global_prompt += usage["prompt"]
        global_completion += usage["completion"]
        global_total += usage["total"]
        steps.append({
            "global_step": len(steps) + 1,
            "member": response["member"],
            "member_round": response["member_round"],
            "line": usage["line"],
            "trace_id": usage["trace_id"],
            "prompt": usage["prompt"],
            "completion": usage["completion"],
            "total": usage["total"],
            "cache_read": usage["cache_read"],
            "cumulative_prompt": global_prompt,
            "cumulative_completion": global_completion,
            "cumulative_total": global_total,
            "previous_prompt": previous_usage["prompt"] if previous_usage else 0,
            "prompt_delta": delta,
            "assistant_replay_estimate": assistant_replay,
            "tool_residual_estimate": tool_residual,
            "schema_or_compaction_drift": drift,
            "previous_category": response_category(previous) if previous else "base",
            "previous_tools": response_tools(previous) if previous else [],
            "current_category": response_category(response),
            "current_tools": response_tools(response),
        })

    exact = token_sum([r["usage"] for r in responses if r["usage"]])
    tool_calls = collections.Counter()
    for response in responses:
        tool_calls.update(response_tools(response))
    category_calls = collections.Counter()
    for name, count in tool_calls.items():
        category_calls[tool_category(name)] += count

    categories = ["base", "read", "write", "shell", "network", "search", "other", "mixed", "none"]
    decomposition = {}
    for category in categories:
        selected = [s for s in steps if s["previous_category"] == category]
        prompt_sum = sum(s["prompt"] for s in selected)
        total_sum = sum(s["total"] for s in selected)
        cache_sum = sum(s["cache_read"] for s in selected)
        decomposition[category] = {
            "steps": len(selected),
            "tool_linked_incremental_prompt_estimate": sum(s["tool_residual_estimate"] or 0 for s in selected),
            "prompt_sum_observed": prompt_sum,
            "total_sum_observed": total_sum,
            "cache_read_sum_observed": cache_sum,
            "uncached_prompt_sum_observed": prompt_sum - cache_sum,
            "percent_of_all_total": total_sum / exact["total"] * 100 if exact["total"] else None,
        }

    final_prompts = sum(
        response["usage"]["prompt"]
        for member_responses in by_member.values()
        for response in [member_responses[-1]]
        if response["usage"]
    )
    accounting = {
        "first_prompts_exact": sum(s["prompt"] for s in steps if s["previous_category"] == "base"),
        "assistant_replay_estimate": sum(s["assistant_replay_estimate"] or 0 for s in steps),
        "tool_linked_incremental_prompt_estimate": sum(s["tool_residual_estimate"] or 0 for s in steps),
        "schema_or_compaction_drift": sum(s["schema_or_compaction_drift"] or 0 for s in steps),
        "unassigned_prompt_exact": sum(u["prompt"] for u in unassigned),
        "historical_prefix_replay_structural": sum(s["previous_prompt"] for s in steps),
        "final_prompt_per_member_sum": final_prompts,
        "historical_prefix_replay_percent_of_prompt": (
            sum(s["previous_prompt"] for s in steps) / exact["prompt"] * 100 if exact["prompt"] else None
        ),
        "uncached_prompt_exact": exact["prompt"] - exact["cache_read"],
    }

    segments = []
    for member, member_responses in by_member.items():
        segment = None
        for response in member_responses:
            index = member_responses.index(response)
            previous = member_responses[index - 1] if index else None
            category = response_category(previous) if previous else "base"
            usage = response["usage"]
            if category in {"base", "none"} or usage is None:
                if segment:
                    segments.append(segment)
                    segment = None
                continue
            if segment is None or segment["category"] != category or segment["member"] != member:
                if segment:
                    segments.append(segment)
                segment = {
                    "member": member,
                    "category": category,
                    "start_round": response["member_round"],
                    "end_round": response["member_round"],
                    "steps": 0,
                    "prompt": 0,
                    "completion": 0,
                    "total": 0,
                }
            segment["end_round"] = response["member_round"]
            segment["steps"] += 1
            segment["prompt"] += usage["prompt"]
            segment["completion"] += usage["completion"]
            segment["total"] += usage["total"]
        if segment:
            segments.append(segment)
    segments.sort(key=lambda s: s["total"], reverse=True)
    if segments:
        segments[0]["percent_of_all_total"] = segments[0]["total"] / exact["total"] * 100 if exact["total"] else None
        segments[0]["percent_of_all_prompt"] = segments[0]["prompt"] / exact["prompt"] * 100 if exact["prompt"] else None

    max_round = {member: max(r["member_round"] for r in items) for member, items in by_member.items()}
    duplicate_rows = []
    for step in steps:
        if step["previous_category"] != "write" or len(step["previous_tools"]) != 1:
            continue
        residual = step["tool_residual_estimate"] or 0
        remaining = max_round[step["member"]] - step["member_round"] + 1
        duplicate_rows.append({
            "member": step["member"],
            "after_round": step["member_round"] - 1,
            "measured_at_round": step["member_round"],
            "tool": step["previous_tools"][0],
            "tool_linked_incremental_prompt_estimate": residual,
            "later_requests_including_next": remaining,
            "duplicate_input_replay_upper_estimate": residual * remaining / 2,
        })
    duplicate_counterfactual = {
        "method": "单一写工具后的 prompt 增量残差 × 后续请求数 ÷ 2；假设同一 Input 双写且历史只追加。是受归因与 token 可加性限制的估算上界，不是实测节省",
        "next_request_only_upper_estimate": sum(row["tool_linked_incremental_prompt_estimate"] / 2 for row in duplicate_rows),
        "all_later_requests_upper_estimate": sum(row["duplicate_input_replay_upper_estimate"] for row in duplicate_rows),
        "expected_model_step_change": 0,
        "rows": duplicate_rows,
    }

    repeated = collections.defaultdict(list)
    for response in responses:
        for progress in response["progress"]:
            if progress["phase"] == "tool_call":
                key = (progress["member"], progress["tool"], progress["args_preview"])
                repeated[key].append(response["member_round"])
    repeated_rows = [
        {"member": key[0], "tool": key[1], "args_preview": key[2], "calls": len(rounds), "rounds": rounds}
        for key, rounds in repeated.items() if len(rounds) > 1
    ]
    repeated_rows.sort(key=lambda r: (-r["calls"], r["tool"] or ""))

    return {
        "method": {
            "tokens": "provider session.event.usage 实测；不是 tokenizer 估算",
            "member_attribution": "启发式：usage FIFO 归到后续首个子代理响应锚点；usage 原事件无 memberId/call_id",
            "tool_decomposition": "prompt_delta - 上一响应 completion 的非负残差；多工具批归 mixed；不是 provider 的工具分项账单",
            "expensive_loop": "同一成员连续 previous_category 相同的实测请求段，按 total_tokens 最大选择",
            "output_preview_limit_chars": 500,
        },
        "file": str(path),
        "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
        "totals_exact": exact,
        "responses": len(responses),
        "members": {member: len(items) for member, items in sorted(by_member.items())},
        "unassigned_usage": unassigned,
        "tool_calls_exact_by_name": dict(tool_calls.most_common()),
        "tool_calls_exact_by_category": dict(category_calls.most_common()),
        "tool_token_decomposition_estimate": decomposition,
        "prompt_accounting_estimate": accounting,
        "expensive_segments": segments[:10],
        "write_input_duplicate_counterfactual": duplicate_counterfactual,
        "repeated_args_preview": repeated_rows[:20],
        "curve": steps,
    }


def analyze_usage_db(path: Path):
    connection = sqlite3.connect(path.as_uri() + "?mode=ro", uri=True)
    try:
        columns = [row[1] for row in connection.execute("PRAGMA table_info(usage_events)")]
        rows = connection.execute(
            "SELECT session, COUNT(*), SUM(prompt_tokens), SUM(completion_tokens), "
            "SUM(total_tokens), SUM(cache_read_tokens) FROM usage_events "
            "GROUP BY session ORDER BY SUM(prompt_tokens) DESC"
        ).fetchall()
        runs = connection.execute(
            "SELECT session, run_id, COUNT(*), SUM(prompt_tokens), SUM(completion_tokens), "
            "SUM(total_tokens), SUM(cache_read_tokens), MIN(created_ms), MAX(created_ms) "
            "FROM usage_events GROUP BY session, run_id ORDER BY MIN(created_ms)"
        ).fetchall()
        raw_curve = connection.execute(
            "SELECT id, created_ms, session, model, prompt_tokens, completion_tokens, "
            "total_tokens, cache_read_tokens FROM usage_events ORDER BY created_ms, id"
        ).fetchall()
        cumulative = collections.defaultdict(int)
        curve = []
        for row in raw_curve:
            cumulative[row[2]] += row[6]
            curve.append({
                "id": row[0], "created_ms": row[1], "session": row[2], "model": row[3],
                "prompt": row[4], "completion": row[5], "total": row[6],
                "cache_read": row[7], "cumulative_total_for_session": cumulative[row[2]],
            })
        return {
            "path": str(path),
            "bytes": path.stat().st_size,
            "columns": columns,
            "sessions": [
                {"session": row[0], "calls": row[1], "prompt": row[2], "completion": row[3], "total": row[4], "cache_read": row[5], "uncached_prompt": row[2] - row[5]}
                for row in rows
            ],
            "runs": [
                {"session": row[0], "run_id": row[1], "calls": row[2], "prompt": row[3], "completion": row[4], "total": row[5], "cache_read": row[6], "first_created_ms": row[7], "last_created_ms": row[8]}
                for row in runs
            ],
            "curve": curve,
        }
    finally:
        connection.close()


def main():
    parser = argparse.ArgumentParser()
    parser.add_argument("--trace-dir", type=Path, required=True)
    parser.add_argument("--detail", type=Path, required=True)
    parser.add_argument("--usage-db", type=Path)
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()

    files = sorted(args.trace_dir.glob("*.trace.jsonl"))
    inventory = []
    unique = {}
    for path in files:
        rows = usage_events(path)
        inventory.append({"file": path.name, "bytes": path.stat().st_size, **token_sum(rows)})
        for row in rows:
            key = row["trace_id"] or f"{path}:{row['line']}"
            unique.setdefault(key, row)
    report = {
        "corpus": {
            "directory": str(args.trace_dir),
            "trace_files": len(files),
            "raw_usage": token_sum([row for path in files for row in usage_events(path)]),
            "deduplicated_usage": token_sum(list(unique.values())),
            "dedup_key": "meta.trace_id；缺失时 file:line",
            "files": inventory,
        },
        "detail": detail_analysis(args.detail),
    }
    if args.usage_db:
        report["usage_db_read_only"] = analyze_usage_db(args.usage_db)
    text = json.dumps(report, ensure_ascii=False, indent=2) + "\n"
    if args.output:
        args.output.write_text(text, encoding="utf-8")
    print(text, end="")


if __name__ == "__main__":
    main()
