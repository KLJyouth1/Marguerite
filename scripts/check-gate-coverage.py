#!/usr/bin/env python3
"""List scripts/check-* coverage by scripts/verify.sh.

The orphan baseline only shrinks. Never register a new orphan to make this check
pass: new names are rejected against HEAD, and stale/nonexistent entries fail.
"""
from __future__ import annotations

import json
import re
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPTS_DIR = ROOT / "scripts"
VERIFY = SCRIPTS_DIR / "verify.sh"
BASELINE = SCRIPTS_DIR / "gate-coverage-baseline.json"
CHECKER_NAME = re.compile(r"^check-.+\.(?:py|ps1|cjs|mjs|sh)$")
DATE = re.compile(r"^\d{4}-\d{2}-\d{2}$")

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")


def active_shell_lines(text: str) -> list[tuple[int, str]]:
    """Return line numbers and code with comments outside quotes removed."""
    result: list[tuple[int, str]] = []
    for lineno, raw in enumerate(text.splitlines(), 1):
        single = False
        double = False
        escaped = False
        code: list[str] = []
        for index, char in enumerate(raw):
            if escaped:
                code.append(char)
                escaped = False
                continue
            if char == "\\" and not single:
                code.append(char)
                escaped = True
                continue
            if char == "'" and not double:
                single = not single
                code.append(char)
                continue
            if char == '"' and not single:
                double = not double
                code.append(char)
                continue
            if char == "#" and not single and not double and (
                index == 0 or raw[index - 1].isspace()
            ):
                break
            code.append(char)
        result.append((lineno, "".join(code)))
    return result


def load_baseline(path: Path) -> tuple[list[dict[str, str]], list[str]]:
    if not path.is_file():
        return [], [f"基线文件不存在: {path.relative_to(ROOT).as_posix()}"]
    try:
        data = json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, json.JSONDecodeError) as exc:
        return [], [f"基线不是合法 JSON: {exc}"]
    if not isinstance(data, dict) or not isinstance(data.get("_policy"), str) or not isinstance(data.get("orphans"), list):
        return [], ["基线必须为含 _policy 与 orphans 数组的对象"]
    entries: list[dict[str, str]] = []
    errors: list[str] = []
    seen: set[str] = set()
    for index, entry in enumerate(data["orphans"]):
        if not isinstance(entry, dict) or set(entry) != {"name", "reason", "owner", "since"}:
            errors.append(f"基线条目 #{index + 1} 必须且只能含 name/reason/owner/since")
            continue
        if not all(isinstance(entry.get(key), str) and entry[key].strip() for key in ("name", "reason", "owner", "since")):
            errors.append(f"基线条目 #{index + 1} 的四个字段都必须是非空字符串")
            continue
        name = entry["name"]
        if not CHECKER_NAME.fullmatch(name):
            errors.append(f"基线名称不是 checker 文件名: {name}")
        if name in seen:
            errors.append(f"基线重复条目: {name}")
        if not DATE.fullmatch(entry["since"]):
            errors.append(f"基线日期必须为 YYYY-MM-DD: {name}")
        seen.add(name)
        entries.append(entry)
    return entries, errors


def head_baseline_names() -> set[str] | None:
    if not (ROOT / ".git").exists():
        return None
    process = subprocess.run(
        ["git", "show", "HEAD:scripts/gate-coverage-baseline.json"],
        cwd=ROOT,
        capture_output=True,
        text=True,
        encoding="utf-8",
        check=False,
    )
    if process.returncode != 0:
        return None
    try:
        data = json.loads(process.stdout)
        return {entry["name"] for entry in data["orphans"]}
    except (KeyError, TypeError, json.JSONDecodeError):
        return None


def main() -> int:
    checkers = sorted(
        path for path in SCRIPTS_DIR.iterdir()
        if path.is_file() and CHECKER_NAME.fullmatch(path.name)
    )
    active = active_shell_lines(VERIFY.read_text(encoding="utf-8-sig"))
    references: dict[str, list[int]] = {}
    for checker in checkers:
        references[checker.name] = [line for line, code in active if checker.name in code]

    baseline_entries, errors = load_baseline(BASELINE)
    baseline = {entry["name"]: entry for entry in baseline_entries}
    checker_names = {checker.name for checker in checkers}
    for name in sorted(set(baseline) - checker_names):
        errors.append(f"基线条目无法对应实际文件: {name}")
    for name in sorted(set(baseline) & checker_names):
        if references[name]:
            errors.append(f"基线孤儿已接通，应删除基线条目: {name}")

    head_names = head_baseline_names()
    if head_names is not None:
        for name in sorted(set(baseline) - head_names):
            errors.append(f"基线只允许减少，不允许新增: {name}")

    new_orphans: list[str] = []
    for checker in checkers:
        lines = references[checker.name]
        reachable = bool(lines)
        if not reachable and checker.name not in baseline:
            new_orphans.append(checker.name)
        print(
            f"{checker.name} / {'yes' if reachable else 'no'} / "
            f"{','.join(map(str, lines)) if lines else '-'} / "
            f"{'reachable' if reachable else 'orphan'}"
        )

    for name in new_orphans:
        print(f"[FAIL] 未登记在基线里的孤儿: {name}")
    for error in errors:
        print(f"[FAIL] {error}")
    referenced = sum(bool(lines) for lines in references.values())
    print(f"SUMMARY checkers={len(checkers)} referenced={referenced} unreferenced={len(checkers) - referenced}")
    if new_orphans:
        return 1
    if errors:
        return 2
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
