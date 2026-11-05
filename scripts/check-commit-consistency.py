#!/usr/bin/env python3
"""Fail when tracked source references files that a fresh checkout cannot use.

Two defect classes are reported:
  referenced_untracked      a tracked source imports a file that exists only locally
  tracked_reference_missing a tracked source imports a file absent from the worktree

The audit covers Rust ``mod name;`` declarations (including ``#[path = ...]``)
and webui static/dynamic imports, re-exports, and ``require`` calls. Only tracked
referrers are parsed; that is deliberate: the question is whether the committed
surface can stand on its own, not whether untracked code is internally complete.

Exit codes: 0 = consistent, 1 = inconsistencies found, 2 = audit could not run.
``--self-test`` uses synthetic references and never changes the git index.
"""

from __future__ import annotations

import argparse
import posixpath
import re
import subprocess
import sys
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

REPO_ROOT = Path(__file__).resolve().parent.parent
RUST_SUFFIX = ".rs"
WEBUI_SUFFIXES = {
    ".cjs", ".cts", ".css", ".js", ".jsx", ".json", ".less", ".mjs",
    ".mts", ".sass", ".scss", ".ts", ".tsx", ".vue",
}
RESOLVE_SUFFIXES = (
    "", ".ts", ".tsx", ".d.ts", ".js", ".jsx", ".vue", ".json", ".css", ".scss",
    ".sass", ".less", ".mjs", ".cjs", ".mts", ".cts",
)
MOD_DECL = re.compile(
    r"^[ \t]*(?:pub(?:\([^)]*\))?[ \t]+)?mod[ \t]+([A-Za-z_][A-Za-z0-9_]*)[ \t]*;",
    re.MULTILINE,
)
MOD_INLINE = re.compile(
    r"^[ \t]*(?:pub(?:\([^)]*\))?[ \t]+)?mod[ \t]+([A-Za-z_][A-Za-z0-9_]*)\s*\{",
    re.MULTILINE,
)
RUST_NONCODE = re.compile(
    r"//[^\n]*|/\*.*?\*/|r(#+)\".*?\"\1|\"(?:\\.|[^\"\\])*\"|'(?:\\.|[^'\\])*'",
    re.DOTALL,
)
PATH_ATTR = re.compile(r"#\s*\[\s*path\s*=\s*['\"]([^'\"]+)['\"]\s*\]")
IMPORT_FROM = re.compile(
    r"^[ \t]*(?:import|export)\s+[^;]*?\s+from\s*['\"]([^'\"]+)['\"]",
    re.MULTILINE,
)
IMPORT_SIDE_EFFECT = re.compile(r"^[ \t]*import\s*['\"]([^'\"]+)['\"]", re.MULTILINE)
IMPORT_DYNAMIC = re.compile(r"\bimport\s*\(\s*['\"]([^'\"]+)['\"]\s*\)")
REQUIRE_CALL = re.compile(r"\brequire\s*\(\s*['\"]([^'\"]+)['\"]\s*\)")


@dataclass(frozen=True)
class Reference:
    source: str
    line: int
    specifier: str
    kind: str
    candidates: tuple[str, ...]


@dataclass(frozen=True)
class Finding:
    category: str
    reference: Reference
    targets: tuple[str, ...]


def posix(path: Path | PurePosixPath) -> str:
    return path.as_posix()


def line_number(text: str, offset: int) -> int:
    return text.count("\n", 0, offset) + 1


def rust_mod_candidates(
    source: str, name: str, explicit_path: str | None = None,
    inline_modules: tuple[str, ...] = (),
) -> tuple[str, ...]:
    source_path = PurePosixPath(source)
    if explicit_path is not None:
        base = source_path.parent
        for module in inline_modules:
            base /= module
        return (posixpath.normpath(posix(base / explicit_path)),)
    if source_path.name in {"lib.rs", "main.rs", "mod.rs"}:
        base = source_path.parent
    else:
        base = source_path.parent / source_path.stem
    for module in inline_modules:
        base /= module
    return tuple(dict.fromkeys((
        posixpath.normpath(posix(base / f"{name}.rs")),
        posixpath.normpath(posix(base / name / "mod.rs")),
    )))


def mask_rust_noncode(text: str) -> str:
    return RUST_NONCODE.sub(
        lambda match: "".join("\n" if char == "\n" else " " for char in match.group()), text
    )


def rust_inline_scopes(text: str) -> list[tuple[str, int, int]]:
    openings = {match.end() - 1: match.group(1) for match in MOD_INLINE.finditer(text)}
    stack: list[tuple[str | None, int]] = []
    scopes: list[tuple[str, int, int]] = []
    for offset, char in enumerate(text):
        if char == "{":
            stack.append((openings.get(offset), offset))
        elif char == "}" and stack:
            name, opening = stack.pop()
            if name is not None:
                scopes.append((name, opening, offset))
    return scopes


def rust_references(source: str, text: str) -> list[Reference]:
    refs: list[Reference] = []
    lines = text.splitlines()
    scanned = mask_rust_noncode(text)
    scopes = rust_inline_scopes(scanned)
    for match in MOD_DECL.finditer(scanned):
        line = line_number(text, match.start())
        explicit_path = None
        for previous in range(line - 2, max(-1, line - 8), -1):
            stripped = lines[previous].strip()
            if not stripped:
                continue
            if not stripped.startswith("#"):
                break
            attr = PATH_ATTR.search(stripped)
            if attr:
                explicit_path = attr.group(1)
        inline_modules = tuple(
            name for name, opening, closing in sorted(scopes, key=lambda scope: scope[1])
            if opening < match.start() < closing
        )
        refs.append(Reference(
            source, line, match.group(1), "rust-mod",
            rust_mod_candidates(source, match.group(1), explicit_path, inline_modules),
        ))
    return refs


def mask_javascript_noncode(text: str) -> str:
    """Mask comments and template fixtures while preserving offsets and newlines."""
    out = list(text)
    state = "code"
    i = 0
    while i < len(text):
        char = text[i]
        following = text[i + 1] if i + 1 < len(text) else ""
        if state == "code":
            if char == "`":
                out[i] = " "
                state = "template"
            elif char in {"'", '"'}:
                state = char
            elif char == "/" and following == "/":
                out[i] = out[i + 1] = " "
                state = "line-comment"
                i += 1
            elif char == "/" and following == "*":
                out[i] = out[i + 1] = " "
                state = "block-comment"
                i += 1
        elif state == "line-comment":
            if char == "\n":
                state = "code"
            else:
                out[i] = " "
        elif state == "block-comment":
            if char == "*" and following == "/":
                out[i] = out[i + 1] = " "
                state = "code"
                i += 1
            elif char != "\n":
                out[i] = " "
        elif state == "template":
            if char == "\\":
                out[i] = " "
                if i + 1 < len(text):
                    if following != "\n":
                        out[i + 1] = " "
                    i += 1
            elif char == "`":
                out[i] = " "
                state = "code"
            elif char != "\n":
                out[i] = " "
        else:
            if char == "\\":
                i += 1
            elif char == state:
                state = "code"
            elif char == "\n":
                state = "code"
        i += 1
    return "".join(out)


def frontend_candidates(source: str, specifier: str) -> tuple[str, ...]:
    clean_specifier = re.split(r"[?#]", specifier, maxsplit=1)[0]
    if clean_specifier.startswith("@/"):
        raw = posixpath.join("webui/src", clean_specifier[2:])
    elif clean_specifier.startswith(("./", "../")):
        raw = posixpath.join(posixpath.dirname(source), clean_specifier)
    else:
        return ()
    raw = posixpath.normpath(raw)
    if raw == ".." or raw.startswith("../") or raw.startswith("/"):
        return ()

    suffix = PurePosixPath(raw).suffix
    known_asset_suffixes = {
        ".gif", ".html", ".ico", ".jpeg", ".jpg", ".mp3", ".mp4", ".png",
        ".svg", ".wasm", ".wav", ".webm", ".webp", ".woff", ".woff2",
    }
    if suffix not in WEBUI_SUFFIXES | known_asset_suffixes:
        suffix = ""
    bases = [raw]
    if suffix == ".js":
        bases.extend((raw[:-3] + ".ts", raw[:-3] + ".tsx"))
    elif suffix == ".mjs":
        bases.append(raw[:-4] + ".mts")
    elif suffix == ".cjs":
        bases.append(raw[:-4] + ".cts")
    elif not suffix:
        bases = [raw + ext for ext in RESOLVE_SUFFIXES]
        bases.extend(raw + "/index" + ext for ext in RESOLVE_SUFFIXES[1:])
    return tuple(dict.fromkeys(bases))


def frontend_references(source: str, text: str) -> list[Reference]:
    refs: list[Reference] = []
    seen: set[tuple[int, str]] = set()
    scanned = mask_javascript_noncode(text)
    for pattern in (IMPORT_FROM, IMPORT_SIDE_EFFECT, IMPORT_DYNAMIC, REQUIRE_CALL):
        for match in pattern.finditer(scanned):
            specifier = match.group(1)
            candidates = frontend_candidates(source, specifier)
            if not candidates:
                continue
            line = line_number(scanned, match.start())
            if (line, specifier) in seen:
                continue
            seen.add((line, specifier))
            refs.append(Reference(source, line, specifier, "frontend-import", candidates))
    return refs


def classify_reference(
    reference: Reference, tracked: set[str], existing: set[str]
) -> Finding | None:
    present = tuple(path for path in reference.candidates if path in existing)
    if not present:
        return Finding("tracked_reference_missing", reference, ())
    if not any(path in tracked for path in present):
        return Finding("referenced_untracked", reference, present)
    return None


def git_tracked() -> set[str]:
    result = subprocess.run(
        ["git", "ls-files", "-z"], cwd=REPO_ROOT,
        check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
    )
    return {item for item in result.stdout.decode("utf-8").split("\0") if item}


def collect_references(tracked: set[str]) -> list[Reference]:
    refs: list[Reference] = []
    for source in sorted(tracked):
        path = REPO_ROOT / source
        if not path.is_file():
            continue
        is_rust = source.endswith(RUST_SUFFIX)
        is_webui = source.startswith("webui/") and PurePosixPath(source).suffix in WEBUI_SUFFIXES
        if not (is_rust or is_webui):
            continue
        text = path.read_text(encoding="utf-8-sig")
        if is_rust:
            refs.extend(rust_references(source, text))
        if is_webui:
            refs.extend(frontend_references(source, text))
    return refs


def audit() -> tuple[list[Reference], list[Finding], int]:
    tracked = git_tracked()
    references = collect_references(tracked)
    findings: list[Finding] = []
    untracked_targets: set[str] = set()
    for reference in references:
        existing = {path for path in reference.candidates if (REPO_ROOT / path).is_file()}
        finding = classify_reference(reference, tracked, existing)
        if finding is not None:
            findings.append(finding)
            untracked_targets.update(finding.targets)
    return references, findings, len(untracked_targets)


def self_test() -> int:
    tracked = {
        "core/src/lib.rs", "core/src/good.rs", "webui/src/App.vue",
        "webui/src/good.ts", "webui/src/ok.ts",
    }
    existing = tracked | {
        "core/src/team/mod.rs", "webui/src/capabilities/packs/PackPanel.vue",
    }
    refs = [
        Reference("core/src/lib.rs", 1, "team", "rust-mod",
                  ("core/src/team.rs", "core/src/team/mod.rs")),
        Reference("core/src/lib.rs", 2, "good", "rust-mod",
                  ("core/src/good.rs", "core/src/good/mod.rs")),
        Reference("core/src/lib.rs", 3, "missing", "rust-mod",
                  ("core/src/missing.rs", "core/src/missing/mod.rs")),
        Reference("webui/src/App.vue", 4, "@/capabilities/packs/PackPanel.vue",
                  "frontend-import", ("webui/src/capabilities/packs/PackPanel.vue",)),
        Reference("webui/src/App.vue", 5, "./good", "frontend-import",
                  ("webui/src/good.ts",)),
    ]
    got = [classify_reference(ref, tracked, existing) for ref in refs]
    categories = [item.category if item else "ok" for item in got]
    expected = ["referenced_untracked", "ok", "tracked_reference_missing",
                "referenced_untracked", "ok"]
    checks = {
        "two defect classes and valid targets": categories == expected,
        "rust mod.rs resolution": rust_mod_candidates("core/src/lib.rs", "team") ==
            ("core/src/team.rs", "core/src/team/mod.rs"),
        "rust nested module resolution": rust_mod_candidates("core/src/team.rs", "debate") ==
            ("core/src/team/debate.rs", "core/src/team/debate/mod.rs"),
        "explicit path resolution": rust_mod_candidates("core/src/a.rs", "b", "b_tests.rs") ==
            ("core/src/b_tests.rs",),
        "frontend alias resolution": frontend_candidates(
            "webui/src/App.vue", "@/capabilities/packs/PackPanel.vue") ==
            ("webui/src/capabilities/packs/PackPanel.vue",),
        "frontend relative extension resolution": frontend_candidates(
            "webui/src/App.vue", "./good")[:3] == ("webui/src/good", "webui/src/good.ts", "webui/src/good.tsx"),
        "multiline import parsed": len(frontend_references(
            "webui/src/App.vue", "import {\n  x\n} from './good'\n")) == 1,
        "import query stripped": frontend_candidates(
            "webui/src/App.test.ts", "./App.vue?raw") == ("webui/src/App.vue",),
        "dotted extensionless import resolved": "webui/src/views/chat/chat-view.types.ts" in
            frontend_candidates("webui/src/views/chat/index.ts", "./chat-view.types"),
        "template-literal fixtures ignored": len(frontend_references(
            "webui/src/example.test.ts", "const source = `\nimport './missing.js'\n`;\n")) == 0,
        "rust mod parsed": len(rust_references("core/src/lib.rs", "pub mod team;\n")) == 1,
        "rust inline module resolution": rust_references(
            "core/src/lib.rs", "pub mod tests {\n  pub mod dsh_e2e;\n}\n"
        )[0].candidates == ("core/src/tests/dsh_e2e.rs", "core/src/tests/dsh_e2e/mod.rs"),
    }
    failed = [name for name, ok in checks.items() if not ok]
    for name, ok in checks.items():
        print(f"[{'PASS' if ok else 'FAIL'}] {name}")
    print(f"SELFTEST_COUNTEREXAMPLE categories={categories}")
    if failed:
        print(f"[FAIL] commit-consistency self-test: {len(failed)} failed", file=sys.stderr)
        return 1
    print(f"[PASS] commit-consistency self-test: {len(checks)} checks; counterexamples blocked")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true", help="run synthetic counterexamples only")
    args = parser.parse_args()
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
        sys.stderr.reconfigure(encoding="utf-8")
    if args.self_test:
        return self_test()
    try:
        references, findings, unique_untracked = audit()
    except (OSError, UnicodeError, subprocess.CalledProcessError) as exc:
        print(f"[SKIP] commit consistency could not be verified: {exc}", file=sys.stderr)
        return 2

    for finding in findings:
        ref = finding.reference
        targets = ", ".join(finding.targets) if finding.targets else ", ".join(ref.candidates)
        print(f"[{finding.category}] {ref.source}:{ref.line} {ref.kind} {ref.specifier!r} -> {targets}")
    counts = {
        category: sum(1 for finding in findings if finding.category == category)
        for category in ("referenced_untracked", "tracked_reference_missing")
    }
    print(
        f"SUMMARY references={len(references)} "
        f"referenced_untracked={counts['referenced_untracked']} "
        f"tracked_reference_missing={counts['tracked_reference_missing']} "
        f"unique_untracked_targets={unique_untracked}"
    )
    if findings:
        print("[FAIL] tracked source is not self-consistent for a fresh checkout", file=sys.stderr)
        return 1
    print("[PASS] tracked source references are present and tracked")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
