#!/usr/bin/env python3
"""Fail when a settings switch has no real read point.

Why this exists
---------------
"写进配置却没人读" is worse than not shipping the switch at all: the user
believes it works. This gate makes the honesty boundary mechanical:

  * every boolean key accepted by `core/src/gateway/config.rs` must be
    registered in `scripts/setting-readpoints.json`;
  * every registered switch must name at least one production read point
    (a regex that matches a file outside the definition/write path);
  * registry entries that claim a WebUI entry must actually contain that
    key/alias in the named file;
  * `not_effective` / `deleted` entries must carry their honest marker.

A newly added `apply_bool(...)` key without a registry row fails this gate,
which is the "new switch without a read point" contract the audit asked for.

Usage
-----
  python scripts/check-setting-readpoints.py            # gate
  python scripts/check-setting-readpoints.py --self-test
  python scripts/check-setting-readpoints.py --json     # machine readable

Exit codes
----------
0  all switches registered and every wired switch has a read point
1  unregistered switch, missing read point, lying UI entry, or bad status
2  could not verify (registry/config source missing or parser broke)
"""

from __future__ import annotations

import json
import re
import sys
import tempfile
from pathlib import Path

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

REPO_ROOT = Path(__file__).resolve().parent.parent
CONFIG_RS = REPO_ROOT / "core" / "src" / "gateway" / "config.rs"
PERSIST_RS = REPO_ROOT / "core" / "src" / "persistence" / "config.rs"
REGISTRY = REPO_ROOT / "scripts" / "setting-readpoints.json"

UI_ROOTS = [
    "webui/src/components/settings",
    "webui/src/components/setup",
    "webui/src/composables/settings",
    "webui/src/composables/setup",
]

# Deleted-symbol audit surface: code only. Docs/archives/.qa-tmp are excluded
# on purpose — they legitimately record what was removed.
SOURCE_ROOTS = [
    "core/src",
    "core/tests",
    "tui/src",
    "gui/src-tauri/src",
    "webui/src",
    "pyengine/src",
    "workbench/backend",
    "scripts",
]
SOURCE_SUFFIXES = {
    ".rs", ".ts", ".vue", ".js", ".mjs", ".cjs", ".py",
    ".toml", ".json", ".yaml", ".yml", ".sh", ".cmd", ".ps1",
}
EXCLUDED_DIRS = {"node_modules", "target", "target-a1", "dist", "__pycache__", ".git"}
SKIP_FILES = {REGISTRY.resolve(), Path(__file__).resolve()}

VALID_STATUS = {"wired", "ui_only", "mirror", "not_effective", "deleted"}

# Boolean keys accepted by config.patch but deliberately not presented as
# settings switches. Each must carry a reason; this is the explicit whitelist.
NOT_A_SETTING = {
    # (none today — keep the dict so future API-only toggles have to be named)
}

CALL_RE = re.compile(
    r'apply_bool\s*\(\s*(?:&patches\s*,\s*|[a-z_][a-z0-9_]*\s*,\s*)"([^"]+)"\s*,\s*&mut\s+cfg\.([a-z_][a-z0-9_.]*)'
)
UI_LITERAL_RE = re.compile(r"""['"]([a-z][a-z0-9_]*(?:\.[A-Za-z0-9_]+)+)['"]""")
SECTION_RE = re.compile(r"pub\s+([a-z_][a-z0-9_]*)\s*:\s*[A-Za-z_:<> ,]+,")


def read(path: Path) -> str:
    return path.read_text(encoding="utf-8", errors="replace")


def snake_key(key: str) -> str:
    """Normalize camelCase segments so camel/snake aliases share one registry row."""
    out = []
    for part in key.split("."):
        part = re.sub(r"(?<!^)(?=[A-Z])", "_", part).lower()
        out.append(part)
    return ".".join(out)


def config_sections() -> set[str]:
    text = read(PERSIST_RS)
    return {m.group(1) for m in SECTION_RE.finditer(text)}


def slot_key(path: str) -> str:
    """Config field path -> JSON key accepted by config.patch.

    A few serde layouts intentionally nest a field under a different section:
    `Config.dream` is `memory.dream.*`, and the self-learning flag lives at
    `squilla_router.self_learning.enabled` while its struct field is
    `Config.squilla_router.enabled`.
    """
    if path.startswith("dream."):
        return "memory." + path
    if path == "squilla_router.enabled":
        return "squilla_router.self_learning.enabled"
    return path


def switch_keys() -> dict[str, str]:
    """Boolean config.patch keys -> raw key text (for evidence)."""
    text = read(CONFIG_RS)
    keys: dict[str, str] = {}
    for m in CALL_RE.finditer(text):
        raw, slot = m.group(1), m.group(2)
        keys[snake_key(slot_key(slot))] = raw
    return keys


def ui_files() -> list[Path]:
    files: list[Path] = []
    for rel in UI_ROOTS:
        root = REPO_ROOT / rel
        if not root.is_dir():
            continue
        for path in root.rglob("*"):
            if path.suffix in {".ts", ".vue"} and not path.name.endswith(
                (".test.ts", ".spec.ts")
            ):
                files.append(path)
    return files


def ui_literals(files: list[Path]) -> dict[str, list[str]]:
    found: dict[str, list[str]] = {}
    for path in files:
        text = read(path)
        for literal in UI_LITERAL_RE.findall(text):
            found.setdefault(snake_key(literal), []).append(
                str(path.relative_to(REPO_ROOT))
            )
    return found


def check_ui_entry(entry: dict) -> str | None:
    ui = str(entry.get("ui") or "")
    if not ui.startswith("webui/src"):
        return None
    path = REPO_ROOT / ui
    if not path.is_file():
        return f"UI 文件不存在: {ui}"
    text = read(path)
    aliases = [str(a) for a in entry.get("aliases", [])] or [str(entry.get("key", ""))]
    for alias in aliases:
        if "." in alias:
            hit = f"'{alias}'" in text or f'"{alias}"' in text
        else:
            hit = re.search(rf"\b{re.escape(alias)}\b", text) is not None
        if hit:
            return None
    return f"UI 文件 {ui} 里找不到 key/alias: {aliases}"


def check_readpoints(entry: dict) -> str | None:
    points = entry.get("readpoints") or []
    if not points:
        return "wired/ui_only 条目没有 readpoints"
    for point in points:
        path = REPO_ROOT / str(point.get("file") or "")
        if not path.is_file():
            return f"读取点文件不存在: {point.get('file')}"
        pattern = str(point.get("pattern") or "")
        try:
            if re.search(pattern, read(path)) is None:
                return f"读取点未命中: {point.get('file')} :: {pattern}"
        except re.error as exc:
            return f"读取点正则非法: {pattern} ({exc})"
    return None


def unregistered_switch_keys(keys: dict[str, str], registry: dict) -> list[str]:
    """Boolean config keys with no registry row and no explicit non-setting allowlist."""
    return sorted(k for k in keys if k not in registry and k not in NOT_A_SETTING)


def mask_comments(text: str) -> str:
    """Blank `//` and `/* */` comments while keeping every newline/line number."""
    out = list(text)
    i = 0
    n = len(text)
    in_line = False
    in_block = False
    while i < n:
        if in_line:
            if text[i] == "\n":
                in_line = False
            else:
                out[i] = " "
            i += 1
            continue
        if in_block:
            if text.startswith("*/", i):
                out[i] = out[i + 1] = " "
                i += 2
                in_block = False
                continue
            if text[i] != "\n":
                out[i] = " "
            i += 1
            continue
        if text.startswith("//", i):
            out[i] = out[i + 1] = " "
            i += 2
            in_line = True
            continue
        if text.startswith("/*", i):
            out[i] = out[i + 1] = " "
            i += 2
            in_block = True
            continue
        i += 1
    return "".join(out)


def scope_files(scope: str) -> list[Path]:
    if scope == "repo_source":
        roots = SOURCE_ROOTS
    elif scope == "core":
        roots = ["core/src", "core/tests"]
    else:
        candidate = REPO_ROOT / scope
        if candidate.is_absolute() and candidate.is_file():
            return [candidate]
        return [candidate] if candidate.is_file() else []

    files: list[Path] = []
    for rel in roots:
        root = REPO_ROOT / rel
        if not root.is_dir():
            continue
        for path in root.rglob("*"):
            if not path.is_file() or path.suffix not in SOURCE_SUFFIXES:
                continue
            if any(part in EXCLUDED_DIRS for part in path.relative_to(REPO_ROOT).parts):
                continue
            files.append(path)
    return files


def find_symbol_refs(name: str, scope: str) -> list[tuple[str, int]]:
    pattern = re.compile(
        r"(?<![A-Za-z0-9_])" + re.escape(name) + r"(?![A-Za-z0-9_])"
    )
    refs: list[tuple[str, int]] = []
    for path in scope_files(scope):
        if path.resolve() in SKIP_FILES:
            continue
        text = mask_comments(read(path))
        for match in pattern.finditer(text):
            line = text.count("\n", 0, match.start()) + 1
            try:
                shown = str(path.relative_to(REPO_ROOT))
            except ValueError:
                shown = str(path)
            refs.append((shown, line))
    return refs


def deleted_symbol_failures(entries: list[dict]) -> list[str]:
    issues: list[str] = []
    for entry in entries:
        name = str(entry.get("name") or "")
        scope = str(entry.get("scope") or "")
        reason = str(entry.get("reason") or "")
        if not name or not scope:
            issues.append(f"BAD_DELETED_SYMBOL_ENTRY: {entry!r}")
            continue
        for file, line in find_symbol_refs(name, scope):
            issues.append(f"DANGLING_SYMBOL: {name} @ {file}:{line}（{reason}）")
    return issues


def self_test_deleted_symbols() -> tuple[bool, str]:
    """Prove the scanner catches a dangling reference and clears a comment-only one."""
    with tempfile.TemporaryDirectory() as tmp:
        dangling = Path(tmp) / "dangling.rs"
        dangling.write_text('fn t() { parse_flag("1"); }', encoding="utf-8")
        clean = Path(tmp) / "clean.rs"
        clean.write_text("// parse_flag was removed\n", encoding="utf-8")
        caught = bool(
            deleted_symbol_failures(
                [{"name": "parse_flag", "scope": str(dangling), "reason": "selftest"}]
            )
        )
        cleared = not find_symbol_refs("parse_flag", str(clean))
        ok = caught and cleared
        return ok, f"caught={caught} comment_only_cleared={cleared}"


def main(argv: list[str]) -> int:
    self_test = "--self-test" in argv
    as_json = "--json" in argv

    if not REGISTRY.is_file():
        print("REGISTRY_MISSING", file=sys.stderr)
        print("SCANNED=0")
        return 2
    if not CONFIG_RS.is_file() or not PERSIST_RS.is_file():
        print("CONFIG_SOURCE_MISSING", file=sys.stderr)
        print("SCANNED=0")
        return 2

    try:
        document = json.loads(read(REGISTRY))
        registry = document.get("entries", {})
        deleted_symbols = document.get("deleted_symbols", [])
        keys = switch_keys()
        literals = ui_literals(ui_files())
        _sections = config_sections()  # parsed for diagnostics / future axes
    except Exception as exc:  # noqa: BLE001 - report, never fake a pass
        print(f"PARSE_ERROR: {exc}", file=sys.stderr)
        print("SCANNED=0")
        return 2

    failures: list[str] = []
    rows: list[dict[str, object]] = []

    for key in unregistered_switch_keys(keys, registry):
        failures.append(f"UNREGISTERED_SWITCH: {key}（config.rs 接受该布尔键但未登记读取点）")

    failures.extend(deleted_symbol_failures(deleted_symbols))

    for key in NOT_A_SETTING:
        if key not in keys:
            failures.append(f"STALE_WHITELIST: {key} 已不在 config.rs 的 apply_bool 清单里，请删除白名单行")

    for key, entry in sorted(registry.items()):
        status = str(entry.get("status") or "")
        note = str(entry.get("note") or "")
        if status not in VALID_STATUS:
            failures.append(f"BAD_STATUS: {key} -> {status!r}")
            continue

        ui_error = check_ui_entry(entry) if status in {"wired", "ui_only", "not_effective"} else None
        if ui_error:
            failures.append(f"UI_ENTRY: {key} -> {ui_error}")

        if status in {"wired", "ui_only"}:
            read_error = check_readpoints(entry)
            if read_error:
                failures.append(f"NO_READPOINT: {key} -> {read_error}")
        elif status == "mirror":
            if not note:
                failures.append(f"MIRROR_WITHOUT_NOTE: {key}")
        elif status == "not_effective":
            marker = str(entry.get("ui_marker") or "")
            doc = str(entry.get("documented_in") or "")
            if not marker or re.search(marker, read(REPO_ROOT / str(entry.get("ui")))) is None:
                failures.append(f"NOT_EFFECTIVE_UI_MARKER: {key}")
            if not doc or key not in read(REPO_ROOT / doc):
                failures.append(f"NOT_EFFECTIVE_DOC: {key}")
        elif status == "deleted":
            if key in keys:
                failures.append(f"DELETED_BUT_STILL_ACCEPTED: {key}")
            if key in literals:
                failures.append(f"DELETED_BUT_STILL_IN_UI: {key} -> {literals[key][0]}")

        rows.append(
            {
                "key": key,
                "status": status,
                "ui": entry.get("ui") or "",
                "readpoints": len(entry.get("readpoints") or []),
                "note": note,
            }
        )

    # A UI switch literal whose top segment is a real config section but that
    # never appears in the registry is the "new fake switch" shape.
    # (Unregistered boolean config keys are already rejected above; this block
    # only exists to point at the UI file when a literal is clearly config-shaped.)
    for key, files in sorted(literals.items()):
        if key in registry or key in keys:
            continue
        # Only flag real config-shaped switch names: the first segment must be a
        # Config section (`card.enabled` / `draft.runtimes.enabled` are UI state).
        if key.split(".")[0] in _sections and key.endswith(
            (".enabled", ".parallel_enabled", ".require_approval", ".auto_decompose")
        ):
            failures.append(f"UI_LITERAL_WITHOUT_REGISTRY: {key} -> {files[0]}")

    if self_test:
        probe = {"fake.new_switch": "fake"}
        detected = unregistered_switch_keys(probe, registry) == ["fake.new_switch"]
        print(f"SELFTEST= {'PASS' if detected else 'FAIL'} (unregistered switch fake.new_switch is rejected)")
        if not detected:
            failures.append("SELFTEST_FAILED")
        deleted_ok, detail = self_test_deleted_symbols()
        print(f"DELETED_SYMBOL_SELFTEST= {'PASS' if deleted_ok else 'FAIL'} ({detail})")
        if not deleted_ok:
            failures.append("DELETED_SYMBOL_SELFTEST_FAILED")

    if as_json:
        print(f"SCANNED={len(keys)}", file=sys.stderr)
        print(json.dumps(
            {"rows": rows, "deleted_symbols": len(deleted_symbols), "failures": failures},
            ensure_ascii=False,
            indent=2,
        ))
    else:
        print(f"SCANNED={len(keys)}")
        print(f"SETTING READPOINT AUDIT switches={len(keys)} registered={len(registry)}")
        for row in rows:
            print(
                f"  [{row['status']:12}] {row['key']:45} readpoints={row['readpoints']} "
                f"ui={row['ui']}"
            )
        print(f"DELETED SYMBOL AUDIT symbols={len(deleted_symbols)} dangling={len([f for f in failures if f.startswith('DANGLING_SYMBOL')])}")
        for failure in failures:
            print(f"[FAIL] {failure}")

    if not keys:
        print("[FAIL] 扫描面为 0：config.rs 未解析出任何 apply_bool 布尔键", file=sys.stderr)
        return 1
    if failures:
        print(f"AUDIT_NAME=setting-readpoints FAILED ({len(failures)} issue(s))")
        return 1
    print("AUDIT_NAME=setting-readpoints OK")
    return 0


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:]))
