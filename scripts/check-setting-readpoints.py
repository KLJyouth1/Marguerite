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
    # stderr 也要配：失败原因走 stderr，只配 stdout 时 Windows 按 cp936 落盘，
    # 父进程用 utf-8 读回来是乱码，靠消息子串断言的自测会永久失配（判据坏死）。
    if hasattr(sys.stderr, "reconfigure"):
        sys.stderr.reconfigure(encoding="utf-8")

REPO_ROOT = Path(__file__).resolve().parent.parent
CONFIG_RS = REPO_ROOT / "core" / "src" / "gateway" / "config.rs"
PERSIST_RS = REPO_ROOT / "core" / "src" / "persistence" / "config.rs"
PY_CONFIG_RPC = REPO_ROOT / "pyengine" / "src" / "opensquilla" / "gateway" / "rpc_config.py"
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
# 所有 apply_* 接收分支（不只布尔）：用来核对 RECOGNIZED_PATCHES 类型表。
APPLY_CALL_RE = re.compile(
    r'apply_(?:bool|str|usize|u64|i64|f64)\s*\(\s*(?:&patches\s*,\s*|[a-z_][a-z0-9_]*\s*,\s*)"([^"]+)"\s*,\s*&mut\s+cfg\.([a-z_][a-z0-9_.]*)'
)
PATCH_KIND_ENTRY_RE = re.compile(
    r'\(\s*"([a-z][a-z0-9_.]*)"\s*,\s*PatchKind::[A-Za-z]+\s*,?\s*\)'
)
# Rust 类型表带类型名，用于与 Python `_PATCH_KINDS` 逐键比对。
RUST_PATCH_KIND_RE = re.compile(
    r'\(\s*"([a-z][a-z0-9_.]*)"\s*,\s*PatchKind::([A-Za-z]+)\s*,?\s*\)'
)
PY_PATCH_KIND_ENTRY_RE = re.compile(
    r'"([a-zA-Z][a-zA-Z0-9_.]*)"\s*:\s*"(bool|str|str_or_null|uint|int|float|array|duration)"\s*,'
)
PY_KIND_TO_RUST = {
    "bool": "Bool",
    "str": "Str",
    "str_or_null": "StrOrNull",
    "uint": "UInt",
    "int": "Int",
    "float": "Float",
    "array": "Array",
    "duration": "Duration",
}
# 手工分支处理的键（不走 apply_* 闭包），类型表里有、apply 清单里没有是正常的。
MANUAL_HANDLED = {
    "memory.embedding.model",
    "model.api_key",
    "model.timeout_secs",
    "llm_request_timeout_seconds",
    "model_routing.candidate_models",
}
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
    if path.startswith("embeddings."):
        # `memory.embedding.*` 是前端契约名，槽位是 `cfg.embeddings.*`。
        return "memory.embedding." + path.split(".", 1)[1]
    if path == "squilla_router.enabled":
        return "squilla_router.self_learning.enabled"
    return path


def type_slot_key(path: str) -> str:
    """槽位路径 -> 补丁键（类型表口径，不做 self_learning 重映射）。"""
    if path.startswith("dream."):
        return "memory." + path
    if path.startswith("embeddings."):
        return "memory.embedding." + path.split(".", 1)[1]
    return path


def accepted_patch_keys(text: str) -> set[str]:
    """`apply_*` 真正接收的键（归一化大小写别名后）。"""
    return {
        snake_key(type_slot_key(m.group(2)))
        for m in APPLY_CALL_RE.finditer(text)
    }


def recognized_patch_keys(text: str) -> set[str]:
    """`RECOGNIZED_PATCHES` 类型表声明的键。"""
    return {snake_key(m.group(1)) for m in PATCH_KIND_ENTRY_RE.finditer(text)}


def patch_type_table_drift(text: str) -> list[str]:
    """类型表与真实接收分支必须一一对应，任何一侧漂移都会让回报撒谎。

    - 分支有、表里无：键会被误报为 `unrecognized_key`（用户看到「被忽略」，
      实际已生效）；
    - 表里有、分支无：键会被当正常键，但值仍被静默丢弃（本轮要根除的形状）。
    """
    accepted = accepted_patch_keys(text)
    table = recognized_patch_keys(text)
    issues = [
        f"PATCH_TABLE_MISSING: {key}（apply_* 接收但 RECOGNIZED_PATCHES 未登记，会被误报为 unrecognized）"
        for key in sorted(accepted - table)
    ]
    issues += [
        f"PATCH_TABLE_STALE: {key}（RECOGNIZED_PATCHES 声明但无 apply_* 分支，仍会被静默丢弃）"
        for key in sorted(table - accepted - MANUAL_HANDLED)
    ]
    return issues


def _python_patch_kind_block(text: str) -> str:
    """只取 `_PATCH_KINDS = { ... }` 字面块，避免误扫同文件其它字典。"""
    start = text.find("_PATCH_KINDS")
    if start < 0:
        return ""
    brace = text.find("{", start)
    if brace < 0:
        return ""
    end = text.find("\n}", brace)
    return text[brace : end if end >= 0 else len(text)]


def _python_safe_path_block(text: str) -> str:
    start = text.find("_SAFE_WRITE_PATCH_PATHS")
    if start < 0:
        return ""
    brace = text.find("{", start)
    if brace < 0:
        return ""
    end = text.find("\n)", brace)
    return text[brace : end if end >= 0 else len(text)]


def rust_patch_kinds(text: str) -> dict[str, str]:
    return {m.group(1): m.group(2) for m in RUST_PATCH_KIND_RE.finditer(text)}


def python_patch_kinds(text: str) -> dict[str, str]:
    return {
        m.group(1): PY_KIND_TO_RUST[m.group(2)]
        for m in PY_PATCH_KIND_ENTRY_RE.finditer(_python_patch_kind_block(text))
    }


def python_safe_patch_paths(text: str) -> set[str]:
    return {
        m.group(1)
        for m in re.finditer(
            r'"([a-z][a-z0-9_.]*)"\s*,', _python_safe_path_block(text)
        )
    }


def patch_kind_parity_failures(rust_text: str, py_text: str) -> list[str]:
    """Rust 与 Python 对同一键的类型判定必须一致，否则两条写路径回包会分叉。

    - 交集键类型不同：同一份输入在一条路上被点名、另一条路静默接受；
    - Python safe 白名单里的键在 Python 类型表缺失：该键的类型错误不会被点名。
    """
    rust = rust_patch_kinds(rust_text)
    py = python_patch_kinds(py_text)
    if not py:
        return ["PATCH_KIND_TABLE_MISSING: 无法解析 rpc_config.py 的 _PATCH_KINDS"]
    failures = [
        f"PATCH_KIND_DRIFT: {key}（Rust {rust[key]} ↔ Python {py[key]}，同一输入会得到不同判定）"
        for key in sorted(set(rust) & set(py))
        if rust[key] != py[key]
    ]
    failures += [
        f"PATCH_KIND_MISSING: {key}（safe 白名单接收但 Python 类型表未登记，类型错误不会点名）"
        for key in sorted(python_safe_patch_paths(py_text) - set(py))
    ]
    return failures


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

    failures.extend(patch_type_table_drift(read(CONFIG_RS)))
    failures.extend(patch_kind_parity_failures(read(CONFIG_RS), read(PY_CONFIG_RPC)))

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
        fake = (
            'apply_bool(guard, "missing", &mut cfg.guard.missing);\n'
            'const RECOGNIZED_PATCHES: &[(&str, PatchKind)] = &[\n'
            '    ("guard.syntax", PatchKind::Bool),\n'
            '    ("memory.embedding.model", PatchKind::StrOrNull),\n'
            '];\n'
        )
        drift = patch_type_table_drift(fake)
        drift_ok = any("PATCH_TABLE_MISSING: guard.missing" in item for item in drift)
        print(
            f"PATCH_TABLE_SELFTEST= {'PASS' if drift_ok else 'FAIL'} "
            f"(apply 有、类型表无的键会被点名)"
        )
        if not drift_ok:
            failures.append("PATCH_TABLE_SELFTEST_FAILED")
        fake_kinds_rust = (
            'const RECOGNIZED_PATCHES: &[(&str, PatchKind)] = &[\n'
            '    ("naming.enabled", PatchKind::Bool),\n'
            '    ("privacy.disable_network_observability", PatchKind::Bool),\n'
            "];\n"
        )
        fake_kinds_py = (
            "_PATCH_KINDS: dict[str, str] = {\n"
            '    "naming.enabled": "str",\n'
            '    "privacy.disable_network_observability": "bool",\n'
            "}\n"
            "_SAFE_WRITE_PATCH_PATHS = frozenset(\n"
            "    {\n"
            '        "naming.enabled",\n'
            '        "skills.coding_mode",\n'
            "    }\n"
            ")\n"
        )
        kind_failures = patch_kind_parity_failures(fake_kinds_rust, fake_kinds_py)
        drift_named = any("PATCH_KIND_DRIFT: naming.enabled" in item for item in kind_failures)
        missing_named = any(
            "PATCH_KIND_MISSING: skills.coding_mode" in item for item in kind_failures
        )
        kind_ok = drift_named and missing_named
        print(
            f"PATCH_KIND_SELFTEST= {'PASS' if kind_ok else 'FAIL'} "
            f"(Rust/Python 类型不一致与 safe 键漏登记都会被点名)"
        )
        if not kind_ok:
            failures.append("PATCH_KIND_SELFTEST_FAILED")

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
