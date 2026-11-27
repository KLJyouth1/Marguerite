#!/usr/bin/env python3
"""仓库内最小变异运行器（Python 版）。

背景：`cargo-mutants` 只覆盖 Rust；本仓的域名白名单在 `pyengine/` 的 Python 侧，
需要一个同样可审计的最小实现。设计目标是**可判定、可恢复、可复跑**，不是功能齐全：

- 算子（与任务清单一一对应）：
  `>=`++>`/`>`++>`>=`、`<=`/`<`、`0`<->`1`、`True`<->`False`、
  `and`<->`or`、删除 `not`、把 `if <cond>:` 守卫改成 `if False:`；
- 逐变异体三态以上分列：KILLED / SURVIVED / TIMEOUT / NOT_RUN（并带 reason）；
- 用 Python `tokenize` 定位，**只改代码 token**，不碰注释与字符串/文档串；
- 任何异常都会在 finally 里把原文件写回，另有 `--restore-only` 兜底。

用法：
  python scripts/mutation/python_mutants.py \
      --file pyengine/src/opensquilla/sandbox/domain_validation.py \
      --tests pyengine/tests/test_sandbox/test_domain_whitelist_properties.py \
              pyengine/tests/test_sandbox/test_network_policy_v2.py \
      --max 60 --timeout 180 --out docs/audit/python-mutants-domain.json
"""

from __future__ import annotations

import argparse
import json
import os
import re
import subprocess
import sys
import time
import tokenize
from dataclasses import asdict, dataclass
from pathlib import Path


@dataclass(frozen=True)
class Mutant:
    mutant_id: str
    path: str
    line: int
    col: int
    end_col: int
    operator: str
    description: str
    original: str
    replacement: str


def _file_backup(path: Path) -> Path:
    return path.with_suffix(path.suffix + ".mutbak")


def restore(path: Path) -> None:
    backup = _file_backup(path)
    if backup.exists():
        path.write_bytes(backup.read_bytes())
        backup.unlink()


def _read_tokens(source: str):
    tokens = []
    readline = iter(source.splitlines(keepends=True)).__next__
    try:
        for token in tokenize.generate_tokens(readline):
            tokens.append(token)
    except (tokenize.TokenError, IndentationError):
        pass
    return tokens


def _comment_lines(source: str) -> set[int]:
    """注释行与字符串（含 docstring）行：一律不改。"""
    skip: set[int] = set()
    for token in _read_tokens(source):
        if token.type in (tokenize.COMMENT, tokenize.STRING):
            for row in range(token.start[0], token.end[0] + 1):
                skip.add(row)
    return skip


def _guard_conditions(tokens, skip_lines: set[int]):
    """找同一行内的 `if <cond>:`，返回 (row, cond_start_col, colon_col)。"""
    found = []
    for index, token in enumerate(tokens):
        if token.type != tokenize.NAME or token.string != "if":
            continue
        row = token.start[0]
        if row in skip_lines:
            continue
        depth = 0
        cond_start = None
        for follower in tokens[index + 1 :]:
            if follower.type in (tokenize.NL, tokenize.NEWLINE, tokenize.ENDMARKER):
                break
            if follower.start[0] != row:
                cond_start = None
                break
            if cond_start is None and follower.type not in (tokenize.INDENT, tokenize.DEDENT):
                cond_start = follower.start[1]
            if follower.type == tokenize.OP:
                if follower.string in "([{":
                    depth += 1
                elif follower.string in ")]}":
                    depth -= 1
                elif follower.string == ":" and depth == 0:
                    if cond_start is not None and follower.start[1] > cond_start:
                        found.append((row, cond_start, follower.start[1]))
                    break
    return found


def collect_mutants(path: Path) -> list[Mutant]:
    source = path.read_text(encoding="utf-8")
    tokens = _read_tokens(source)
    skip_lines = _comment_lines(source)
    mutants: list[Mutant] = []
    seen: set[tuple[int, int, str]] = set()

    def add(row, col, end_col, operator, description, original, replacement):
        key = (row, col, operator)
        if key in seen:
            return
        seen.add(key)
        mutants.append(
            Mutant(
                mutant_id=f"{path.name}:{row}:{col}:{operator}",
                path=str(path),
                line=row,
                col=col,
                end_col=end_col,
                operator=operator,
                description=description,
                original=original,
                replacement=replacement,
            )
        )

    for token in tokens:
        if token.type in (tokenize.COMMENT, tokenize.STRING):
            continue
        if token.start[0] in skip_lines:
            continue
        row, col = token.start
        end_col = token.end[1]
        value = token.string
        if token.type == tokenize.OP and value in (">=", ">", "<=", "<"):
            pairs = {">=": ">", ">": ">=", "<=": "<", "<": "<="}
            add(row, col, end_col, f"cmp_{value}", f"{value} -> {pairs[value]}", value, pairs[value])
        elif token.type == tokenize.NAME and value in ("and", "or"):
            other = "or" if value == "and" else "and"
            add(row, col, end_col, f"bool_{value}", f"{value} -> {other}", value, other)
        elif token.type == tokenize.NAME and value in ("True", "False"):
            other = "False" if value == "True" else "True"
            add(row, col, end_col, "bool_literal", f"{value} -> {other}", value, other)
        elif token.type == tokenize.NAME and value == "not":
            add(row, col, end_col, "not_removed", "删除 not", "not", "")
        elif token.type == tokenize.NUMBER and value in ("0", "1"):
            other = "1" if value == "0" else "0"
            add(row, col, end_col, "num_0_1", f"{value} -> {other}", value, other)

    for row, cond_start, colon_col in _guard_conditions(tokens, skip_lines):
        line_text = source.splitlines()[row - 1]
        add(
            row,
            cond_start,
            colon_col,
            "guard_false",
            f"守卫条件改为 False: {line_text.strip()}",
            line_text[cond_start:colon_col],
            " False",
        )
    return mutants


def apply_mutant(path: Path, mutant: Mutant) -> None:
    source = path.read_text(encoding="utf-8")
    lines = source.splitlines(keepends=True)
    line = lines[mutant.line - 1]
    lines[mutant.line - 1] = line[: mutant.col] + mutant.replacement + line[mutant.end_col :]
    path.write_text("".join(lines), encoding="utf-8")


def select(mutants: list[Mutant], limit: int) -> list[Mutant]:
    """按算子轮转取样，保证每个算子都有代表，且总数不超过 limit。"""
    groups: dict[str, list[Mutant]] = {}
    for mutant in mutants:
        groups.setdefault(mutant.operator, []).append(mutant)
    for group in groups.values():
        group.sort(key=lambda item: (item.line, item.col))
    order = sorted(groups)
    picked: list[Mutant] = []
    cursor = 0
    while len(picked) < limit and any(groups[name] for name in order):
        name = order[cursor % len(order)]
        cursor += 1
        if groups[name]:
            picked.append(groups[name].pop(0))
    picked.sort(key=lambda item: (item.line, item.col, item.operator))
    return picked


def classify(returncode: int, output: str, timed_out: bool) -> tuple[str, str]:
    if timed_out:
        return "TIMEOUT", "超过超时阈值"
    if returncode == 0:
        return "SURVIVED", "测试全绿：变异未被任何断言发现"
    lowered = output.lower()
    if "syntaxerror" in lowered or "indentationerror" in lowered:
        return "NOT_RUN", "syntax_error（变异体不可编译，不计对错）"
    if "error collecting" in lowered or "modulenotfounderror" in lowered or "importerror" in lowered:
        return "NOT_RUN", "env_collect_error"
    return "KILLED", "测试变红"


def main() -> int:
    parser = argparse.ArgumentParser()
    parser.add_argument("--file", required=True)
    parser.add_argument("--tests", nargs="+", required=True)
    parser.add_argument("--max", type=int, default=60)
    parser.add_argument("--timeout", type=int, default=180)
    parser.add_argument("--out", required=True)
    parser.add_argument("--restore-only", action="store_true")
    parser.add_argument(
        "--mutant",
        action="append",
        default=None,
        help="按 mutant_id 正则精确复跑（可重复），用于证明补测后原变异体会变红",
    )
    parser.add_argument("--pythonpath", default="pyengine/src")
    parser.add_argument("--only-op", action="append", default=None)
    args = parser.parse_args()

    path = Path(args.file)
    if args.restore_only:
        restore(path)
        print(f"restored {path}")
        return 0

    mutants = collect_mutants(path)
    if args.only_op:
        mutants = [m for m in mutants if m.operator in set(args.only_op)]
    if args.mutant:
        patterns = [re.compile(item) for item in args.mutant]
        mutants = [m for m in mutants if any(p.search(m.mutant_id) for p in patterns)]
    selected = select(mutants, args.max)
    if not selected:
        print("没有可运行的变异体", file=sys.stderr)
        return 2

    original = path.read_bytes()
    backup = _file_backup(path)
    backup.write_bytes(original)

    env = dict(os.environ)
    env["PYTHONPATH"] = os.pathsep.join(
        [args.pythonpath] + ([env["PYTHONPATH"]] if env.get("PYTHONPATH") else [])
    )
    env["HYPOTHESIS_PROFILE"] = "mutation"

    results = []
    started = time.time()
    try:
        for index, mutant in enumerate(selected, start=1):
            apply_mutant(path, mutant)
            began = time.time()
            timed_out = False
            try:
                completed = subprocess.run(
                    [sys.executable, "-m", "pytest", "-q", "-x", *args.tests],
                    capture_output=True,
                    text=True,
                    encoding="utf-8",
                    errors="replace",
                    timeout=args.timeout,
                    env=env,
                )
                returncode = completed.returncode
                output = (completed.stdout or "") + (completed.stderr or "")
            except subprocess.TimeoutExpired:
                returncode = -1
                output = ""
                timed_out = True
            elapsed = round(time.time() - began, 2)
            state, reason = classify(returncode, output, timed_out)
            results.append(
                {
                    **asdict(mutant),
                    "state": state,
                    "reason": reason,
                    "returncode": returncode,
                    "elapsed_s": elapsed,
                }
            )
            print(f"[{index}/{len(selected)}] {state:8s} {mutant.mutant_id} ({elapsed}s)")
            path.write_bytes(original)
    finally:
        path.write_bytes(original)
        backup.unlink(missing_ok=True)

    states = {name: 0 for name in ("KILLED", "SURVIVED", "TIMEOUT", "NOT_RUN")}
    for item in results:
        states[item["state"]] += 1
    denominator = states["KILLED"] + states["SURVIVED"]
    summary = {
        "file": str(path),
        "candidate_mutants": len(mutants),
        "selected_mutants": len(selected),
        "states": states,
        "score_killed_over_killed_plus_survived": (
            round(states["KILLED"] / denominator, 4) if denominator else None
        ),
        "score_including_timeout_in_denominator": (
            round(
                states["KILLED"] / (states["KILLED"] + states["SURVIVED"] + states["TIMEOUT"]),
                4,
            )
            if (states["KILLED"] + states["SURVIVED"] + states["TIMEOUT"])
            else None
        ),
        "elapsed_s": round(time.time() - started, 1),
        "operator_counts": {
            name: sum(1 for item in mutants if item.operator == name)
            for name in sorted({item.operator for item in mutants})
        },
        "results": results,
    }
    out_path = Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(summary, ensure_ascii=False, indent=2), encoding="utf-8")
    print(json.dumps({k: summary[k] for k in summary if k != "results"}, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
