#!/usr/bin/env python3
"""Audit gate reachability in scripts/verify.sh.

Two complementary mechanisms:

  1. Orphan baseline (``check-*`` scripts): the baseline only shrinks. Never
     register a new orphan to make this check pass: new names are rejected
     against HEAD, and stale/nonexistent entries fail.
  2. Named guard manifest (``gate-guard-manifest.json``): scripts that MUST
     have a dispatch entry in verify.sh. ``CHECKER_NAME`` only matches the
     ``check-`` prefix, so underscore-prefixed guards (``check_*``,
     ``calibrate_*``, ``verify_*``) are invisible to mechanism 1. The manifest
     is their only reachability constraint. Widening CHECKER_NAME instead would
     turn 8+ historical underscore scripts into brand-new orphans at once, which
     is a baseline edit the audit is explicitly forbidden to make.
  3. Tracking check: every manifest guard must also be tracked by git. A file
     that exists only in the author's worktree passes mechanism 2 locally and
     vanishes on a fresh clone; mechanism 3 makes that state visible before the
     commit, not after.

Run with --self-test to prove the audit itself cannot go blind.
"""
from __future__ import annotations

import json
import re
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
SCRIPTS_DIR = ROOT / "scripts"
VERIFY = SCRIPTS_DIR / "verify.sh"
BASELINE = SCRIPTS_DIR / "gate-coverage-baseline.json"
GUARD_MANIFEST = SCRIPTS_DIR / "gate-guard-manifest.json"
CHECKER_NAME = re.compile(r"^check-.+\.(?:py|ps1|cjs|mjs|sh)$")
# Named guards are an explicit allow-list, so any script filename is acceptable;
# only the extension is constrained to keep the registry machine-checkable.
GUARD_NAME = re.compile(r"^[A-Za-z0-9_.-]+\.(?:py|ps1|cjs|mjs|sh)$")
DATE = re.compile(r"^\d{4}-\d{2}-\d{2}$")

# A real dispatch line begins with an executable, not a label. Merely mentioning
# scripts/<name> inside require_python / fail_check / `-f` strings must NOT count:
# that is precisely the "change the claim back" threat model of D2.
EXEC_LINE = re.compile(r"""^\s*(?:["']?\$PY["']?|python3?|bash|node|run_check\b)""")
# `run_py_doc_check "<label>" \` + `  scripts/<name>` is a genuine execution site
# (the helper ends in `run_check "$PY" "$script"`), but the script literal sits on
# the continuation line, so EXEC_LINE alone called 5 wired guards "unreachable".
# Only the call form counts here -- a bare mention in a label still does not.
RUN_PY_DOC = re.compile(r"^\s*run_py_doc_check\b")
DISPATCH_CALL = re.compile(r"^\s*(check_[A-Za-z0-9_]+)\s*$")
# INFO-only visibility for underscore-named guards absent from the manifest.
CANDIDATE_NAME = re.compile(
    r"^(?:check_|verify_|calibrate_|assert_|audit_).+\.(?:py|ps1|cjs|mjs|sh)$"
)

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
    # stderr 也要配：失败原因走 stderr，只配 stdout 时 Windows 按 cp936 落盘，
    # 父进程用 utf-8 读回来是乱码，靠消息子串断言的自测会永久失配（判据坏死）。
    if hasattr(sys.stderr, "reconfigure"):
        sys.stderr.reconfigure(encoding="utf-8")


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


def load_guard_manifest(
    path: Path, scripts_dir: Path = SCRIPTS_DIR
) -> tuple[list[dict[str, str]], list[str]]:
    """Return (entries, errors) for the named-guard registry."""
    if not path.is_file():
        return [], [f"具名守卫清单不存在: {path.name}"]
    try:
        data = json.loads(path.read_text(encoding="utf-8-sig"))
    except (OSError, json.JSONDecodeError) as exc:
        return [], [f"具名守卫清单不是合法 JSON: {exc}"]
    if (
        not isinstance(data, dict)
        or not isinstance(data.get("_policy"), str)
        or not isinstance(data.get("guards"), list)
    ):
        return [], ["具名守卫清单必须为含 _policy 与 guards 数组的对象"]
    if not data["guards"]:
        return [], ["具名守卫清单不得为空（空清单会让审计空转）"]
    entries: list[dict[str, str]] = []
    errors: list[str] = []
    seen: set[str] = set()
    required = {"name", "dispatch", "reason", "owner", "since"}
    for index, entry in enumerate(data["guards"]):
        if not isinstance(entry, dict) or set(entry) != required:
            errors.append(
                f"清单条目 #{index + 1} 必须且只能含 name/dispatch/reason/owner/since"
            )
            continue
        if not all(
            isinstance(entry.get(key), str) and entry[key].strip() for key in required
        ):
            errors.append(f"清单条目 #{index + 1} 的五个字段都必须是非空字符串")
            continue
        name, dispatch = entry["name"], entry["dispatch"]
        if not GUARD_NAME.fullmatch(name):
            errors.append(f"清单名称不是脚本文件名: {name}")
        if not re.fullmatch(r"check_[A-Za-z0-9_]+", dispatch):
            errors.append(f"清单 dispatch 不是 check_* 函数名: {dispatch}")
        if name in seen:
            errors.append(f"清单重复条目: {name}")
        if not DATE.fullmatch(entry["since"]):
            errors.append(f"清单日期必须为 YYYY-MM-DD: {name}")
        seen.add(name)
        entries.append(entry)
    for entry in entries:
        if not (scripts_dir / entry["name"]).is_file():
            errors.append(f"具名守卫文件不存在: {entry['name']}")
    return entries, errors


def guard_files_tracked(entries: list[dict[str, str]]) -> list[str]:
    """每个具名守卫必须**已被 git 跟踪**，而不只是存在于本机工作区。

    为什么单列一条：``load_guard_manifest`` 只看 ``scripts/<name>`` 是否落在硬盘上。
    文件在作者机器上存在、却从未 ``git add`` 时，本机这行永远不报；克隆后文件不存在，
    才会在别人机器上炸。同一类错误已发生过一次（``check-gate-facts.py`` /
    ``check-drive-policy.py`` / ``gate-facts.json``）。非 git 环境（tarball 解包）退化为
    WARN 并打印原因，绝不静默跳过。
    """
    if not (ROOT / ".git").exists():
        print(
            "[WARN] 具名守卫入库校验未执行：当前目录不是 git 工作树（如 tarball 解包），"
            "「工作区存在但未跟踪」这一状态无法判定",
            file=sys.stderr,
        )
        return []
    try:
        probe = subprocess.run(
            ["git", "-C", str(ROOT), "rev-parse", "--is-inside-work-tree"],
            capture_output=True, text=True, encoding="utf-8", errors="replace",
        )
    except OSError as exc:
        print(f"[WARN] 具名守卫入库校验未执行：无法执行 git（{exc}）", file=sys.stderr)
        return []
    if probe.returncode != 0:
        print(
            f"[WARN] 具名守卫入库校验未执行：git 不可用（{probe.stderr.strip()}）",
            file=sys.stderr,
        )
        return []
    errors: list[str] = []
    for entry in entries:
        rel = f"scripts/{entry['name']}"
        proc = subprocess.run(
            ["git", "-C", str(ROOT), "ls-files", "--error-unmatch", "--", rel],
            capture_output=True, text=True, encoding="utf-8", errors="replace",
        )
        if proc.returncode != 0:
            errors.append(
                f"具名守卫未入库: {rel}（工作区存在但未被 git 跟踪，克隆上会退化为「文件不存在」）"
            )
    return errors


def executable_lines(name: str, active: list[tuple[int, str]]) -> list[int]:
    """Real execution lines only: an executable starts the line, not a label.

    A bare `name in code` substring test is exactly the hole D2 is about: the
    guard's name also appears in require_python labels, `-f` existence checks
    and fail_check messages, so commenting out the one real call left 5 mentions
    and the audit still said reachable.

    `run_py_doc_check "<label>" \\` + `scripts/<name>` counts as well: that
    helper's last statement is `run_check "$PY" "$script"`, so the call is a
    real execution site. The script literal may sit on the continuation line,
    hence the one-line lookahead; a mention inside the label alone still fails.
    """
    needle = f"scripts/{name}"
    hits: list[int] = []
    for index, (line, code) in enumerate(active):
        if EXEC_LINE.match(code) and needle in code:
            hits.append(line)
            continue
        if RUN_PY_DOC.match(code):
            window = code
            if needle not in window and index + 1 < len(active):
                window = f"{window} {active[index + 1][1]}"
            if needle in window:
                hits.append(line)
    return hits


def all_dispatch_names(active: list[tuple[int, str]]) -> set[str]:
    """check_* functions actually dispatched inside verify.sh's --all block."""
    start = next(
        (
            i
            for i, (_, code) in enumerate(active)
            if 'if [ "$MODE_ALL" -eq 1 ]; then' in code
        ),
        None,
    )
    if start is None:
        return set()
    # The --all block contains nested `if [ "$?" -ne 0 ]; then ... fi` guards;
    # stopping at the first `fi` would truncate the dispatch list to one item.
    depth = 1
    names: set[str] = set()
    for _, code in active[start + 1 :]:
        stripped = code.strip()
        if re.match(r"^if\b", stripped):
            depth += 1
            continue
        if stripped == "fi":
            depth -= 1
            if depth == 0:
                break
            continue
        if stripped.startswith("elif ") or stripped.startswith("else"):
            continue
        match = DISPATCH_CALL.match(code)
        if match:
            names.add(match.group(1))
    return names


def guard_reachability(
    entries: list[dict[str, str]], active: list[tuple[int, str]]
) -> tuple[list[dict], list[str]]:
    """Two independent conditions: a real call exists AND it is dispatched."""
    results: list[dict] = []
    errors: list[str] = []
    dispatched = all_dispatch_names(active)
    for entry in entries:
        name, dispatch = entry["name"], entry["dispatch"]
        lines = executable_lines(name, active)
        in_all = dispatch in dispatched
        results.append(
            {"name": name, "dispatch": dispatch, "exec_lines": lines, "in_all": in_all}
        )
        if not lines:
            errors.append(f"具名硬闸守卫无真实执行行（标签 / -f / 注释均不算）: {name}")
        if not in_all:
            errors.append(
                f"具名硬闸守卫未在 --all 执行链 dispatch: {name} (expect {dispatch})"
            )
    return results, errors


def index_guard_names() -> set[str] | None:
    """Names in the staged/committed manifest, for the shrink-only ratchet.

    The manifest is a new file absent from HEAD, so HEAD alone is useless here;
    fall back to the index copy. Once a commit lands it, HEAD takes precedence.
    """
    if not (ROOT / ".git").exists():
        return None
    refs = (
        "HEAD:scripts/gate-guard-manifest.json",
        ":0:scripts/gate-guard-manifest.json",
    )
    for ref in refs:
        process = subprocess.run(
            ["git", "show", ref],
            cwd=ROOT,
            capture_output=True,
            text=True,
            encoding="utf-8",
            check=False,
        )
        if process.returncode != 0:
            continue
        try:
            data = json.loads(process.stdout)
            return {
                entry["name"]
                for entry in data["guards"]
                if isinstance(entry, dict) and "name" in entry
            }
        except (KeyError, TypeError, json.JSONDecodeError):
            continue
    return None


def self_test() -> int:
    """Prove the audit cannot go blind, using the real D2 threat model.

    Pure in-memory/tempdir: never touches repository files, never deletes anything.
    """
    wired = active_shell_lines(
        'if [ "$MODE_ALL" -eq 1 ]; then\n'
        "  check_quality_gate\n"
        "fi\n"
        "check_quality_gate() {\n"
        '  require_python "质量守恒 (check_quality_gate.py)" || return 0\n'
        "  if [ ! -f scripts/check_quality_gate.py ]; then\n"
        '    fail_check "missing scripts/check_quality_gate.py"\n'
        "  fi\n"
        '  run_check "x" \\\n'
        '    "$PY" scripts/check_quality_gate.py\n'
        "}\n"
        "# scripts/check_wiring_claims.py   <- comment must NOT count\n"
        '  "$PY" scripts/verify_multitenant_ddl.py\n'
    )
    checks: dict[str, bool] = {
        "comment is not an exec line": not executable_lines(
            "check_wiring_claims.py", wired
        ),
        "label/-f mentions are not exec lines": len(
            executable_lines("check_quality_gate.py", wired)
        )
        == 1,
        "real exec line is seen": bool(
            executable_lines("check_quality_gate.py", wired)
        ),
        "--all dispatch is parsed": "check_quality_gate" in all_dispatch_names(wired),
        # `run_py_doc_check` is the dispatcher many checks go through; its script
        # literal sits on the continuation line, so a label-only test would report
        # a wired guard as unreachable (this really happened to 5 guards).
        "run_py_doc_check call is an exec line": len(
            executable_lines(
                "audit_rpc_surface2.py",
                active_shell_lines(
                    "check_rpc_surface() {\n"
                    '  run_py_doc_check "RPC (audit_rpc_surface2.py)" \\\n'
                    "    scripts/audit_rpc_surface2.py\n"
                    "}\n"
                ),
            )
        )
        == 1,
        "label-only run_py_doc_check is not an exec line": not executable_lines(
            "audit_rpc_surface2.py",
            active_shell_lines(
                "check_rpc_surface() {\n"
                '  run_py_doc_check "RPC (audit_rpc_surface2.py)"\n'
                "}\n"
            ),
        ),
    }

    entry = {
        "name": "check_quality_gate.py",
        "dispatch": "check_quality_gate",
        "reason": "r",
        "owner": "o",
        "since": "2026-11-06",
    }
    _, errors = guard_reachability([entry], wired)
    checks["fully wired guard passes"] = not errors

    # Threat model #1: keep every label / -f mention, remove the ONE real call.
    stripped = active_shell_lines(
        'if [ "$MODE_ALL" -eq 1 ]; then\n'
        "  check_quality_gate\n"
        "fi\n"
        "check_quality_gate() {\n"
        '  require_python "质量守恒 (check_quality_gate.py)" || return 0\n'
        "  if [ ! -f scripts/check_quality_gate.py ]; then\n"
        '    fail_check "missing scripts/check_quality_gate.py"\n'
        "  fi\n"
        "}\n"
    )
    _, errors = guard_reachability([entry], stripped)
    checks["removing the real call is rejected"] = any(
        "无真实执行行" in e for e in errors
    )

    # Threat model #2: real call still exists but is no longer dispatched.
    no_dispatch = active_shell_lines(
        'if [ "$MODE_ALL" -eq 1 ]; then\n'
        "  check_other\n"
        "fi\n"
        '  "$PY" scripts/check_quality_gate.py\n'
    )
    _, errors = guard_reachability([entry], no_dispatch)
    checks["dropping the --all dispatch is rejected"] = any(
        "未在 --all" in e for e in errors
    )

    with tempfile.TemporaryDirectory() as tmp:
        tmp_dir = Path(tmp)
        (tmp_dir / "check_quality_gate.py").write_text("x", encoding="utf-8")
        manifest = tmp_dir / "gate-guard-manifest.json"
        good: dict = {"_policy": "x", "guards": [dict(entry)]}
        manifest.write_text(json.dumps(good), encoding="utf-8")
        entries, errors = load_guard_manifest(manifest, tmp_dir)
        checks["valid manifest loads"] = (
            len(entries) == 1
            and entries[0]["dispatch"] == "check_quality_gate"
            and not errors
        )

        good["guards"][0]["name"] = "check_never_exists.py"
        manifest.write_text(json.dumps(good), encoding="utf-8")
        _, errors = load_guard_manifest(manifest, tmp_dir)
        checks["missing guard file is rejected"] = any("文件不存在" in e for e in errors)

        good["guards"][0]["name"] = "check_quality_gate.py"
        del good["guards"][0]["dispatch"]
        manifest.write_text(json.dumps(good), encoding="utf-8")
        _, errors = load_guard_manifest(manifest, tmp_dir)
        checks["missing dispatch field is rejected"] = bool(errors)

        manifest.write_text(json.dumps({"_policy": "x", "guards": []}), encoding="utf-8")
        _, errors = load_guard_manifest(manifest, tmp_dir)
        checks["empty manifest is rejected"] = bool(errors)

        dup = {"_policy": "x", "guards": [dict(entry), dict(entry)]}
        manifest.write_text(json.dumps(dup), encoding="utf-8")
        _, errors = load_guard_manifest(manifest, tmp_dir)
        checks["duplicate entry is rejected"] = any("重复" in e for e in errors)

    bad = [name for name, ok in checks.items() if not ok]
    if bad:
        for name in bad:
            print(f"  [FAIL] {name}")
        print(f"SELFTEST: FAIL ({len(bad)}/{len(checks)})")
        return 1
    print(
        f"SELFTEST: PASS ({len(checks)}/{len(checks)}) "
        "注释/标签/-f 不算执行 · 摘真实调用即红 · 摘 --all dispatch 即红 · 缩结构即红"
    )
    return 0


def main() -> int:
    # A gate that silently stops matching is worse than no gate. Prove the audit
    # itself on every run, not just when someone remembers --self-test.
    selftest_rc = self_test()
    if selftest_rc != 0:
        return selftest_rc

    checkers = sorted(
        path for path in SCRIPTS_DIR.iterdir()
        if path.is_file() and CHECKER_NAME.fullmatch(path.name)
    )
    # 扫描面为 0 时本审计「看起来」照样能跑完：没有 checker 就没有孤儿、没有基线条目
    # 能对上（那些会另报），但**一个脚本都没扫到**本身就说明审计是盲的，必须判红。
    if not checkers:
        print(
            "[FAIL] 扫描面为 0：scripts/ 下没有任何 check-*.py —— 可达性审计等于没跑",
            file=sys.stderr,
        )
        return 1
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

    guard_entries, guard_errors = load_guard_manifest(GUARD_MANIFEST)
    tracked_errors = guard_files_tracked(guard_entries)
    shrink_errors: list[str] = []
    index_names = index_guard_names()
    if index_names is not None:
        removed = sorted(index_names - {e["name"] for e in guard_entries})
        if removed:
            shrink_errors.append(
                f"具名守卫清单缩水（index/HEAD 有、工作区被删）: {', '.join(removed)}"
            )
    guard_results, reach_errors = guard_reachability(guard_entries, active)
    print("--- named guards (gate-guard-manifest.json) ---")
    for item in guard_results:
        lines = item["exec_lines"]
        ok = bool(lines) and item["in_all"]
        print(
            f"{item['name']} / exec={'yes' if lines else 'no'} / "
            f"lines={','.join(map(str, lines)) if lines else '-'} / "
            f"all_dispatch={'yes' if item['in_all'] else 'no'} / "
            f"{'reachable' if ok else 'MISSING-GATE'}"
        )

    # INFO only: underscore-named guard-like scripts covered by neither mechanism.
    registered = {e["name"] for e in guard_entries}
    candidates = sorted(
        path.name
        for path in SCRIPTS_DIR.iterdir()
        if path.is_file()
        and not CHECKER_NAME.fullmatch(path.name)
        and CANDIDATE_NAME.fullmatch(path.name)
        and path.name not in registered
    )
    print(
        f"UNREGISTERED_CANDIDATES total={len(candidates)} "
        "(INFO only — a new guard must still be added to the manifest by a human)"
    )

    for name in new_orphans:
        print(f"[FAIL] 未登记在基线里的孤儿: {name}")
    for error in errors + guard_errors + reach_errors + shrink_errors + tracked_errors:
        print(f"[FAIL] {error}")
    referenced = sum(bool(lines) for lines in references.values())
    print(f"SUMMARY SCANNED={len(checkers)} checkers={len(checkers)} referenced={referenced} unreferenced={len(checkers) - referenced}")
    print(
        f"NAMED_GUARDS total={len(guard_entries)} "
        f"reachable={sum(1 for i in guard_results if i['exec_lines'] and i['in_all'])}"
    )
    if new_orphans or reach_errors or shrink_errors:
        return 1
    if errors or guard_errors or tracked_errors:
        return 2
    return 0


if __name__ == "__main__":
    if "--self-test" in sys.argv[1:]:
        raise SystemExit(self_test())
    raise SystemExit(main())
