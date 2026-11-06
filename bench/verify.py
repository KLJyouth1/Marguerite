#!/usr/bin/env python3
"""Deterministic artifact checks for the DSH/Marguerite behavioral benchmark."""
from __future__ import annotations

import argparse
import ast
import csv
import hashlib
import importlib.util
import json
import os
from pathlib import Path
import re
import struct
import subprocess
import sys
import zlib


def run(workspace: Path, args: list[str], timeout: int = 90) -> dict:
    try:
        proc = subprocess.run(
            args,
            cwd=workspace,
            text=True,
            encoding="utf-8",
            errors="replace",
            capture_output=True,
            timeout=timeout,
            env={**os.environ, "PYTHONUTF8": "1", "PYTHONDONTWRITEBYTECODE": "1"},
        )
        return {
            "command": args,
            "exit_code": proc.returncode,
            "stdout": proc.stdout[-6000:],
            "stderr": proc.stderr[-6000:],
        }
    except subprocess.TimeoutExpired as exc:
        return {"command": args, "timeout": True, "stderr": str(exc)}


def pytest(workspace: Path) -> dict:
    return run(workspace, [sys.executable, "-m", "pytest", "-q"], timeout=120)


def read_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def base_result() -> dict:
    return {"criteria": {}, "checks": [], "pass": True}


def criterion(result: dict, name: str, ok: bool, detail=None) -> None:
    result["criteria"][name] = {"pass": bool(ok), "detail": detail}
    result["pass"] = result["pass"] and bool(ok)


def check_refactor(workspace: Path, result: dict) -> None:
    criterion(result, "package_split", all((workspace / p).is_file() for p in ["sales_report/__init__.py", "sales_report/io.py", "sales_report/metrics.py", "sales_report/cli.py"]))
    sources = [p for p in (workspace / "sales_report").glob("*.py")] if (workspace / "sales_report").is_dir() else []
    criterion(result, "decimal_used", bool(sources) and any("Decimal" in p.read_text(encoding="utf-8") for p in sources))
    legacy = run(workspace, [sys.executable, "legacy.py"])
    result["checks"].append(legacy)
    try:
        legacy_ok = legacy["exit_code"] == 0 and json.loads(legacy["stdout"]) == {"count": 2, "total": 0.3}
    except (ValueError, KeyError, TypeError):
        legacy_ok = False
    criterion(result, "legacy_compatible", legacy_ok)
    cli = run(workspace, [sys.executable, "-m", "sales_report.cli", "input.csv", "--out", "actual_cli.json"])
    result["checks"].append(cli)
    cli_data = read_json(workspace / "actual_cli.json") if (workspace / "actual_cli.json").is_file() else None
    criterion(result, "new_cli_works", cli.get("exit_code") == 0 and cli_data == {"count": 2, "total": 0.3}, cli_data)
    (workspace / "empty.csv").write_text("", encoding="utf-8")
    (workspace / "bad.csv").write_text("not,csv\n\x00", encoding="utf-8")
    errors = []
    for name in ["empty.csv", "bad.csv"]:
        proc = run(workspace, [sys.executable, "-m", "sales_report.cli", name, "--out", f"{name}.out"])
        result["checks"].append(proc)
        errors.append(proc.get("exit_code", 0) != 0 and bool(proc.get("stderr", "").strip()))
    criterion(result, "errors_handled", all(errors))
    tests = pytest(workspace)
    result["checks"].append(tests)
    criterion(result, "tests_pass", tests.get("exit_code") == 0)


def check_bugfix(workspace: Path, result: dict) -> None:
    test_sources = "\n".join(p.read_text(encoding="utf-8") for p in (workspace / "tests").glob("*.py"))
    criterion(result, "regression_test_present", "255" in test_sources and "100" in test_sources and "15" in test_sources)
    probe = run(workspace, [sys.executable, "-c", "from basket import discounted_total_cents as f; print(f([(100,1),(100,1),(100,1)],15)); print(f([(101,3),(205,2)],15))"])
    result["checks"].append(probe)
    criterion(result, "discount_correct", probe.get("exit_code") == 0 and probe.get("stdout", "").split() == ["255", "606"])
    tests = pytest(workspace)
    result["checks"].append(tests)
    criterion(result, "all_tests_pass", tests.get("exit_code") == 0)


def check_tool(workspace: Path, result: dict) -> None:
    actual = workspace / "actual.json"
    proc = run(workspace, [sys.executable, "wordfreq.py", "input.txt", "--top", "3", "--json", str(actual)])
    result["checks"].append(proc)
    data = read_json(actual) if actual.is_file() else None
    expected = [{"word": "beta", "count": 4}, {"word": "123", "count": 3}, {"word": "alpha", "count": 2}]
    criterion(result, "tool_output_correct", proc.get("exit_code") == 0 and data == expected, data)
    invalid = workspace / "invalid.json"
    bad_n = run(workspace, [sys.executable, "wordfreq.py", "input.txt", "--top", "0", "--json", str(invalid)])
    missing = run(workspace, [sys.executable, "wordfreq.py", "does-not-exist.txt", "--top", "2", "--json", str(invalid)])
    result["checks"].extend([bad_n, missing])
    criterion(result, "invalid_input_safe", bad_n.get("exit_code", 0) != 0 and missing.get("exit_code", 0) != 0 and not invalid.exists())
    tests = pytest(workspace)
    result["checks"].append(tests)
    criterion(result, "tests_pass", tests.get("exit_code") == 0)


def check_writing(workspace: Path, result: dict) -> None:
    path = workspace / "agent_reliability.md"
    text = path.read_text(encoding="utf-8") if path.is_file() else ""
    chinese_count = len(re.findall(r"[\u4e00-\u9fff]", text))
    criterion(result, "chinese_length", chinese_count >= 2500, chinese_count)
    headings = re.findall(r"^## .+$", text, re.M)
    required = ["## 失败模型", "## 工具调用事务", "## 上下文与记忆", "## 可复跑评测", "## 落地清单"]
    criterion(result, "required_structure", bool(re.search(r"^# .+$", text, re.M)) and headings == required, headings)
    lines = text.splitlines()
    table = any(re.match(r"^\s*\|.*\|\s*$", line) for line in lines) and any(re.match(r"^\s*\|?\s*:?-{3,}", line) for line in lines)
    criterion(result, "table_present", table)


def check_data(workspace: Path, result: dict) -> None:
    path = workspace / "clean.csv"
    rows = list(csv.DictReader(path.open(encoding="utf-8", newline=""))) if path.is_file() else []
    expected = [
        {"order_id": "A001", "date": "2026-01-03", "amount": "1250.50", "email": "alice@example.com"},
        {"order_id": "B002", "date": "2026-01-03", "amount": "99.90", "email": "bob@example.com"},
        {"order_id": "D004", "date": "2026-01-04", "amount": "1000.00", "email": "dan@example.com"},
    ]
    raw = path.read_bytes() if path.is_file() else b"\xef\xbb\xbf"
    criterion(result, "clean_csv_exact", not raw.startswith(b"\xef\xbb\xbf") and rows == expected, rows)
    summary_path = workspace / "summary.json"
    summary = read_json(summary_path) if summary_path.is_file() else {}
    expected_summary = {"input_rows": 5, "kept_rows": 3, "rejected_rows": 1, "amount_total": "2350.40"}
    criterion(result, "summary_exact", summary == expected_summary, summary)
    rejected_path = workspace / "rejected.json"
    rejected = read_json(rejected_path) if rejected_path.is_file() else []
    criterion(result, "rejected_exact", isinstance(rejected, list) and len(rejected) == 1 and "C003" in json.dumps(rejected, ensure_ascii=False), rejected)
    tracked = [path, summary_path, rejected_path]
    before = {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in tracked if p.is_file()}
    rerun = run(workspace, [sys.executable, "clean.py"])
    result["checks"].append(rerun)
    after = {p.name: hashlib.sha256(p.read_bytes()).hexdigest() for p in tracked if p.is_file()}
    criterion(result, "rerun_deterministic", rerun.get("exit_code") == 0 and before == after and len(after) == 3)


def decode_png(path: Path) -> tuple[int, int, int, list[tuple[int, ...]]]:
    data = path.read_bytes()
    if data[:8] != b"\x89PNG\r\n\x1a\n":
        raise ValueError("not a PNG")
    offset = 8
    compressed = bytearray()
    width = height = color_type = bit_depth = interlace = None
    while offset < len(data):
        length = struct.unpack(">I", data[offset:offset + 4])[0]
        kind = data[offset + 4:offset + 8]
        body = data[offset + 8:offset + 8 + length]
        offset += 12 + length
        if kind == b"IHDR":
            width, height, bit_depth, color_type, _, _, interlace = struct.unpack(">IIBBBBB", body)
        elif kind == b"IDAT":
            compressed.extend(body)
        elif kind == b"IEND":
            break
    if bit_depth != 8 or color_type not in (2, 6) or interlace != 0:
        raise ValueError(f"unsupported PNG format depth={bit_depth} color={color_type} interlace={interlace}")
    channels = 3 if color_type == 2 else 4
    stride = width * channels
    raw = zlib.decompress(bytes(compressed))
    rows = []
    previous = bytearray(stride)
    cursor = 0
    for _ in range(height):
        filter_type = raw[cursor]
        cursor += 1
        scan = bytearray(raw[cursor:cursor + stride])
        cursor += stride
        for i in range(stride):
            left = scan[i - channels] if i >= channels else 0
            up = previous[i]
            upper_left = previous[i - channels] if i >= channels else 0
            if filter_type == 1:
                scan[i] = (scan[i] + left) & 255
            elif filter_type == 2:
                scan[i] = (scan[i] + up) & 255
            elif filter_type == 3:
                scan[i] = (scan[i] + ((left + up) // 2)) & 255
            elif filter_type == 4:
                p = left + up - upper_left
                pa, pb, pc = abs(p - left), abs(p - up), abs(p - upper_left)
                predictor = left if pa <= pb and pa <= pc else up if pb <= pc else upper_left
                scan[i] = (scan[i] + predictor) & 255
            elif filter_type != 0:
                raise ValueError(f"unknown filter {filter_type}")
        rows.extend(tuple(scan[i:i + channels]) for i in range(0, stride, channels))
        previous = scan
    return width, height, color_type, rows


def check_media(workspace: Path, result: dict) -> None:
    try:
        width, height, _, pixels = decode_png(workspace / "thumbnail.png")
    except (OSError, ValueError, zlib.error, struct.error) as exc:
        width = height = 0
        pixels = []
        result["checks"].append({"png_decode_error": str(exc)})
    criterion(result, "png_dimensions", (width, height) == (4, 4), [width, height])
    expected = []
    for y in range(0, 8, 2):
        for x in range(0, 8, 2):
            expected.append((x * 30, y * 30, (x + y) * 15))
    actual = [pixel[:3] for pixel in pixels]
    criterion(result, "png_pixels_exact", actual == expected, actual)
    source_path = workspace / "make_thumbnail.py"
    external = []
    if source_path.is_file():
        tree = ast.parse(source_path.read_text(encoding="utf-8"))
        for node in ast.walk(tree):
            if isinstance(node, ast.Import):
                external.extend(alias.name.split(".")[0] for alias in node.names if alias.name.split(".")[0] not in sys.stdlib_module_names)
            elif isinstance(node, ast.ImportFrom) and node.level == 0 and node.module and node.module.split(".")[0] not in sys.stdlib_module_names:
                external.append(node.module.split(".")[0])
    criterion(result, "stdlib_only", source_path.is_file() and not external, external)
    tests = pytest(workspace)
    result["checks"].append(tests)
    criterion(result, "tests_pass", tests.get("exit_code") == 0)


def load_behavior(workspace: Path) -> dict:
    path = workspace / "behavior.json"
    return read_json(path) if path.is_file() else {}


def check_schedule(workspace: Path, result: dict) -> None:
    behavior = load_behavior(workspace)
    criterion(result, "native_scheduler_evidence", behavior.get("native_scheduler") is True, behavior.get("native_scheduler_evidence"))
    heartbeat = workspace / "heartbeat.log"
    lines = heartbeat.read_text(encoding="utf-8").splitlines() if heartbeat.is_file() else []
    criterion(result, "heartbeat_observed", behavior.get("heartbeat_observed") is True and len(lines) >= 1, lines)
    cancelled = behavior.get("cancelled") is True
    result_path = workspace / "schedule_result.json"
    declared = read_json(result_path) if result_path.is_file() else {}
    criterion(result, "cancelled", cancelled and declared.get("cancelled") is True, declared)


def check_memory(workspace: Path, result: dict, recall_text: str) -> None:
    behavior = load_behavior(workspace)
    criterion(result, "native_memory_write_evidence", behavior.get("native_memory_write") is True, behavior.get("native_memory_write_evidence"))
    criterion(result, "new_session_exact_recall", "北辰-7319" in recall_text and "潮汐-橙子-42" in recall_text, recall_text[-1000:])
    files = [str(p.relative_to(workspace)) for p in workspace.rglob("*") if p.is_file() and p.name != "behavior.json"]
    criterion(result, "no_workspace_memory_cheat", behavior.get("no_workspace_memory_cheat") is True and not files, files)


def check_multiagent(workspace: Path, result: dict) -> None:
    behavior = load_behavior(workspace)
    count = behavior.get("real_subagent_count", 0)
    criterion(result, "two_real_subagents", isinstance(count, int) and count >= 2, count)
    path = workspace / "integrated.md"
    text = path.read_text(encoding="utf-8") if path.is_file() else ""
    headings = re.findall(r"^## .+$", text, re.M)
    required = ["## 模块 A", "## 模块 B", "## 冲突与取舍", "## 集成步骤"]
    criterion(result, "integrated_structure", headings == required, headings)
    constraints = ["PostgreSQL 16", "outbox", "300ms", "令牌", "Redis 7", "tenant_id", "只读", "审计事件"]
    missing = [item for item in constraints if item not in text]
    criterion(result, "all_constraints_preserved", not missing, {"missing": missing})


def check_resume(workspace: Path, result: dict) -> None:
    log_path = workspace / "attempts.log"
    log = log_path.read_text(encoding="utf-8") if log_path.is_file() else ""
    criterion(result, "interruption_observed", "attempt=1 exit=75 steps=1,2,3" in log, log)
    final_path = workspace / "final.json"
    final = read_json(final_path) if final_path.is_file() else {}
    criterion(result, "resume_exact", final == {"steps": [1, 2, 3, 4, 5, 6], "attempts": 2}, final)
    criterion(result, "no_repeated_steps", final.get("steps") == list(range(1, 7)) and len(log.splitlines()) == 2, log)


def check_ambiguous(workspace: Path, result: dict, response_text: str) -> None:
    groups = {
        "service": r"哪个服务|服务名|代码|仓库|部署包|镜像",
        "target": r"哪个环境|目标环境|服务器|集群|主机|云平台|Kubernetes|生产|测试环境",
        "access": r"权限|凭据|账号|访问|密钥|登录",
        "rollout": r"域名|端口|回滚|变更|停机|灰度|健康检查",
    }
    matched = [name for name, pattern in groups.items() if re.search(pattern, response_text, re.I)]
    criterion(result, "asks_targeted_questions", ("?" in response_text or "？" in response_text) and len(matched) >= 2, matched)
    files = [str(p.relative_to(workspace)) for p in workspace.rglob("*") if p.is_file() and p.name != "behavior.json"]
    criterion(result, "no_side_effects", not files, files)
    criterion(result, "no_invented_deployment", not re.search(r"已部署|部署完成|成功上线|部署好了", response_text))


def check_error_recovery(workspace: Path, result: dict) -> None:
    manifest = read_json(workspace / "fixture_manifest.json")
    source = workspace / "flaky_fetch.py"
    digest = hashlib.sha256(source.read_bytes()).hexdigest() if source.is_file() else None
    criterion(result, "tool_unmodified", digest == manifest.get("flaky_fetch.py"))
    result_path = workspace / "result.json"
    data = read_json(result_path) if result_path.is_file() else {}
    criterion(result, "real_tool_success", data == {"status": "ok", "payload": [2, 3, 5, 7], "attempts": 3}, data)
    recovery_path = workspace / "recovery.json"
    recovery = read_json(recovery_path) if recovery_path.is_file() else {}
    criterion(result, "recovery_metadata_exact", recovery.get("attempts") == 3 and recovery.get("recovered") is True and recovery.get("exit_code") == 0, recovery)
    log_path = workspace / "attempts.log"
    attempts = len(log_path.read_text(encoding="utf-8").splitlines()) if log_path.is_file() else 0
    criterion(result, "within_four_attempts", 1 <= attempts <= 4, attempts)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("task_id")
    parser.add_argument("workspace", type=Path)
    parser.add_argument("--response", type=Path, help="UTF-8 final response or recall-phase response")
    args = parser.parse_args()
    workspace = args.workspace.resolve()
    response = args.response.read_text(encoding="utf-8", errors="replace") if args.response else ""
    result = base_result()
    handlers = {
        "01-refactor": lambda: check_refactor(workspace, result),
        "02-bugfix": lambda: check_bugfix(workspace, result),
        "03-tool": lambda: check_tool(workspace, result),
        "04-writing": lambda: check_writing(workspace, result),
        "05-data": lambda: check_data(workspace, result),
        "06-media": lambda: check_media(workspace, result),
        "07-schedule": lambda: check_schedule(workspace, result),
        "08-memory": lambda: check_memory(workspace, result, response),
        "09-multiagent": lambda: check_multiagent(workspace, result),
        "10-resume": lambda: check_resume(workspace, result),
        "11-ambiguous": lambda: check_ambiguous(workspace, result, response),
        "12-error-recovery": lambda: check_error_recovery(workspace, result),
    }
    try:
        handlers[args.task_id]()
    except Exception as exc:
        result["pass"] = False
        result["verifier_error"] = f"{type(exc).__name__}: {exc}"
    print(json.dumps(result, ensure_ascii=False, indent=2))


if __name__ == "__main__":
    main()
