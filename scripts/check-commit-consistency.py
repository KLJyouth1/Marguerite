#!/usr/bin/env python3
"""Fail when tracked source references files that a fresh checkout cannot use.

Three defect classes are reported:

  fatal (exit 1)
  tracked_reference_missing a tracked source references a file absent from the worktree
  staged_empty              a referenced path is absent from HEAD and its staged blob
                            is empty (intent-to-add or an actually staged empty file),
                            so there is no real staged content to stand on

  PENDING_TRACK (counted and printed, **not** a failure)
  referenced_untracked      a tracked source references a file that exists in the
                            worktree but has not been committed yet

Why the split (2026-11-10): this repository runs with an explicit "do not commit"
rule for long stretches, so new gate scripts are referenced from ``verify.sh``
before they are committed. Reporting that as the same class as "references a file
that does not exist" made the first check red for a reason unrelated to code
quality -- the same failure mode ``check-doc-links.py`` had with gitignored
targets. A transient state must not be laundered into a pass either: the file has
to exist on disk (otherwise it is ``tracked_reference_missing``, still fatal), and
``verify.sh --all`` prints the PENDING_TRACK count so a growing number stays
visible.

The audit covers Rust ``mod name;`` declarations (including ``#[path = ...]``),
webui static/dynamic imports, re-exports, and ``require`` calls, plus literal
``scripts/...`` dependencies in ``verify.sh``. Only tracked
referrers are parsed; that is deliberate: the question is whether the committed
surface can stand on its own, not whether untracked code is internally complete.

Exit codes: 0 = consistent (PENDING_TRACK items may be listed), 1 = fatal
inconsistencies found, 2 = audit could not run.
``--self-test`` uses synthetic references plus a temporary Git repository; it never
changes the current repository's index.
"""

from __future__ import annotations

import argparse
import os
import posixpath
import re
import subprocess
import sys
import tempfile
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
AUTOMATION_SCRIPT_REF = re.compile(
    r"(?<![A-Za-z0-9_.-])"
    r"scripts/[A-Za-z0-9_./-]+\.(?:py|mjs|cjs|sh|cmd|ps1|json)"
    r"(?![A-Za-z0-9_.-])"
)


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


def automation_references(source: str, text: str) -> list[Reference]:
    """Find literal script dependencies in the unified gate."""
    refs: list[Reference] = []
    for line, content in enumerate(text.splitlines(), start=1):
        if content.lstrip().startswith("#"):
            continue
        for match in AUTOMATION_SCRIPT_REF.finditer(content):
            target = match.group(0)
            refs.append(
                Reference(source, line, target, "automation-script", (target,))
            )
    return refs


def classify_reference(
    reference: Reference, tracked: set[str], existing: set[str],
    staged_empty: set[str] | None = None,
    staged: set[str] | None = None,
) -> Finding | None:
    present = tuple(path for path in reference.candidates if path in existing)
    if not present:
        return Finding("tracked_reference_missing", reference, ())
    # `tracked` is HEAD, while `staged` is the real index. A path missing from
    # the index is a staged deletion or untracked file, not fresh-checkout proof.
    candidates = present if staged is None else tuple(path for path in present if path in staged)
    empty = staged_empty or set()
    empty_new: list[str] = []
    for path in candidates:
        if path in empty and path not in tracked:
            empty_new.append(path)
            continue
        if path in tracked or (staged is not None and path in staged):
            return None
    if empty_new:
        return Finding("staged_empty", reference, tuple(empty_new))
    return Finding("referenced_untracked", reference, present)


EMPTY_BLOB = "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391"


def partition_findings(findings: list[Finding]) -> tuple[list[Finding], list[Finding]]:
    """把「暂时状态」与「真坏」分开：返回 (fatal, pending)。

    `referenced_untracked` 只说明目标文件还没提交（本仓长期「不 commit」纪律下的
    常态），它在工作区里是存在的；文件真不存在由 `tracked_reference_missing` 报，
    仍然判红。两者混成一档，会让「本轮不 commit」直接把门禁染红 —— 红的原因与
    代码质量无关，人就会学会无视这道门禁（与 check-doc-links 对 gitignored 目标
    的误报是同一个病）。pending 一律计数打印，不进 PASS 的暗处。
    """
    pending = [f for f in findings if f.category == "referenced_untracked"]
    fatal = [f for f in findings if f.category != "referenced_untracked"]
    return fatal, pending


def git_tracked() -> set[str]:
    """Paths present in HEAD, not merely named by the index."""
    result = subprocess.run(
        ["git", "ls-tree", "-r", "--name-only", "-z", "HEAD"], cwd=REPO_ROOT,
        check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
    )
    return {item for item in result.stdout.decode("utf-8").split("\0") if item}


def git_staged() -> set[str]:
    result = subprocess.run(
        ["git", "ls-files", "-z"], cwd=REPO_ROOT,
        check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
    )
    return {item for item in result.stdout.decode("utf-8").split("\0") if item}


def git_staged_empty() -> set[str]:
    """Paths tracked in the index whose staged blob is the empty blob.

    ``git add -N`` records a path with the empty blob, so the path shows up in
    ``git ls-files`` while a plain ``git commit`` still drops it. A fresh
    checkout of that commit then lacks the file a tracked source imports.
    """
    result = subprocess.run(
        ["git", "ls-files", "--stage", "-z"], cwd=REPO_ROOT,
        check=True, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
    )
    empty: set[str] = set()
    for record in result.stdout.decode("utf-8").split("\0"):
        if not record:
            continue
        meta, _, path = record.partition("\t")
        if meta.split()[1:2] == [EMPTY_BLOB]:
            empty.add(path)
    return empty


def collect_references(tracked: set[str]) -> tuple[list[Reference], int]:
    """Return (references, scanned) where ``scanned`` is the number of source files
    actually parsed. A zero count is a blind audit, not a clean one: the previous
    implementation reported ``referenced_untracked=0`` for a tree where the audited
    sources were absent from HEAD and the index held only empty blobs — an empty
    set and an unscanned set looked identical in the report.
    """
    refs: list[Reference] = []
    scanned = 0
    for source in sorted(tracked):
        path = REPO_ROOT / source
        if not path.is_file():
            continue
        is_rust = source.endswith(RUST_SUFFIX)
        is_webui = source.startswith("webui/") and PurePosixPath(source).suffix in WEBUI_SUFFIXES
        is_automation = source == "scripts/verify.sh"
        if not (is_rust or is_webui or is_automation):
            continue
        text = path.read_text(encoding="utf-8-sig")
        scanned += 1
        if is_rust:
            refs.extend(rust_references(source, text))
        if is_webui:
            refs.extend(frontend_references(source, text))
        if is_automation:
            refs.extend(automation_references(source, text))
    return refs, scanned


def audit() -> tuple[list[Reference], list[Finding], int, int]:
    head = git_tracked()
    staged = git_staged()
    staged_empty = git_staged_empty()
    references, scanned = collect_references(head | staged)
    findings: list[Finding] = []
    untracked_targets: set[str] = set()
    for reference in references:
        existing = {path for path in reference.candidates if (REPO_ROOT / path).is_file()}
        finding = classify_reference(reference, head, existing, staged_empty, staged)
        if finding is not None:
            findings.append(finding)
            untracked_targets.update(finding.targets)
    return references, findings, len(untracked_targets), scanned


def real_git_self_test() -> int:
    """Exercise intent-to-add and empty/nonempty staged blobs in a temp repo."""
    original_root = REPO_ROOT

    def git(repo: Path, *args: str) -> None:
        env = {
            key: value for key, value in os.environ.items()
            if key not in {"GIT_DIR", "GIT_INDEX_FILE", "GIT_WORK_TREE"}
        }
        subprocess.run(
            ["git", *args], cwd=repo, env=env, check=True,
            stdout=subprocess.PIPE, stderr=subprocess.PIPE,
        )

    def findings_by_module() -> dict[str, str]:
        _, findings, _, _ = audit()
        return {
            finding.reference.specifier: finding.category
            for finding in findings
        }

    try:
        with tempfile.TemporaryDirectory(prefix="commit-consistency-git-") as tmp:
            repo = Path(tmp)
            git(repo, "init", "--quiet")
            git(repo, "config", "user.name", "Gate Self Test")
            git(repo, "config", "user.email", "gate-selftest@example.invalid")
            source = repo / "core" / "src"
            source.mkdir(parents=True)
            (source / "lib.rs").write_text("pub mod head_empty;\n", encoding="utf-8")
            (source / "head_empty.rs").write_bytes(b"")
            git(repo, "add", ".")
            git(repo, "commit", "--quiet", "-m", "baseline")

            (source / "lib.rs").write_text(
                "pub mod head_empty;\npub mod ita;\npub mod staged;\npub mod empty;\n",
                encoding="utf-8",
            )
            (source / "ita.rs").write_text("pub fn ita() {}\n", encoding="utf-8")
            (source / "staged.rs").write_text("pub fn staged() {}\n", encoding="utf-8")
            (source / "empty.rs").write_bytes(b"")
            git(repo, "add", "-N", "core/src/ita.rs", "core/src/empty.rs")
            git(repo, "add", "core/src/staged.rs")

            globals()["REPO_ROOT"] = repo
            observed = findings_by_module()
            print(f"SELFTEST_GIT_INTENT_TO_ADD findings={observed}")
            expected = {"ita": "staged_empty", "empty": "staged_empty"}
            if observed != expected:
                print(f"[SELFTEST FAIL] intent-to-add/HEAD-empty mismatch: expected {expected}")
                return 1

            git(repo, "add", "core/src/ita.rs")
            observed = findings_by_module()
            print(f"SELFTEST_GIT_NONEMPTY_STAGED findings={observed}")
            expected = {"empty": "staged_empty"}
            if observed != expected:
                print(f"[SELFTEST FAIL] nonempty staged content was not accepted: expected {expected}")
                return 1

            git(repo, "add", "core/src/empty.rs")
            observed = findings_by_module()
            print(f"SELFTEST_GIT_EMPTY_STAGED findings={observed}")
            if observed != expected:
                print(f"[SELFTEST FAIL] empty staged content must remain visible: expected {expected}")
                return 1

            # 盲扫必须与「扫过且干净」长得不一样：换成一个只有非源码文件的仓库，
            # SCANNED 必须为 0，而不是因为「没有发现任何引用」而报一致。
            blind = repo / "blind"
            blind.mkdir()
            (blind / "README.md").write_text("no auditable sources here\n", encoding="utf-8")
            git(blind, "init", "--quiet")
            git(blind, "config", "user.name", "Gate Self Test")
            git(blind, "config", "user.email", "gate-selftest@example.invalid")
            git(blind, "add", ".")
            git(blind, "commit", "--quiet", "-m", "docs only")
            globals()["REPO_ROOT"] = blind
            _, _, _, scanned = audit()
            print(f"SELFTEST_GIT_BLIND_SCAN scanned={scanned}")
            if scanned != 0:
                print(f"[SELFTEST FAIL] blind scan must report scanned=0, got {scanned}")
                return 1

            print("[SELFTEST OK] real Git HEAD/index states match the consistency contract")
            return 0
    finally:
        globals()["REPO_ROOT"] = original_root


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
    staged_empty = {"core/src/team/mod.rs"}
    staged = tracked | {"core/src/team/mod.rs"}
    got_staged = [
        classify_reference(ref, tracked, existing, staged_empty, staged)
        for ref in refs
    ]
    staged_categories = [item.category if item else "ok" for item in got_staged]
    staged_expected = ["staged_empty", "ok",
                        "tracked_reference_missing", "referenced_untracked", "ok"]
    # 「本轮不 commit」导致的 referenced_untracked 必须与「真不存在」分档：
    # 前者计数打印但不判红，后者仍然判红。
    split_fatal, split_pending = partition_findings([
        Finding("referenced_untracked", refs[3],
                ("webui/src/capabilities/packs/PackPanel.vue",)),
        Finding("tracked_reference_missing", refs[2], ()),
    ])
    checks = {
        "two defect classes and valid targets": categories == expected,
        "staged empty blob is its own defect class": staged_categories == staged_expected,
        "untracked-but-present is PENDING_TRACK, absent stays fatal": (
            [item.category for item in split_pending] == ["referenced_untracked"]
            and [item.category for item in split_fatal] == ["tracked_reference_missing"]
        ),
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
        "automation scripts parsed without comment false positives": [
            ref.specifier
            for ref in automation_references(
                "scripts/verify.sh",
                "# scripts/ignored.py\n"
                "  \"$PY\" scripts/webui_e2e_summary.py --playwright-rc \"$rc\"\n",
            )
        ] == ["scripts/webui_e2e_summary.py"],
    }
    failed = [name for name, ok in checks.items() if not ok]
    for name, ok in checks.items():
        print(f"[{'PASS' if ok else 'FAIL'}] {name}")
    print(f"SELFTEST_COUNTEREXAMPLE categories={categories}")
    if failed:
        print(f"[FAIL] commit-consistency self-test: {len(failed)} failed", file=sys.stderr)
        return 1
    print(f"[PASS] commit-consistency self-test: {len(checks)} checks; counterexamples blocked")
    return real_git_self_test()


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
        references, findings, unique_untracked, scanned = audit()
    except (OSError, UnicodeError, subprocess.CalledProcessError) as exc:
        print(f"[SKIP] commit consistency could not be verified: {exc}", file=sys.stderr)
        return 2

    fatal, pending = partition_findings(findings)
    for finding in fatal:
        ref = finding.reference
        targets = ", ".join(finding.targets) if finding.targets else ", ".join(ref.candidates)
        print(f"[{finding.category}] {ref.source}:{ref.line} {ref.kind} {ref.specifier!r} -> {targets}")
    for finding in pending:
        ref = finding.reference
        targets = ", ".join(finding.targets) if finding.targets else ", ".join(ref.candidates)
        print(f"[PENDING_TRACK] {ref.source}:{ref.line} {ref.kind} {ref.specifier!r} -> {targets}"
              "  (exists in worktree, not committed)")
    counts = {
        category: sum(1 for finding in findings if finding.category == category)
        for category in ("referenced_untracked", "tracked_reference_missing", "staged_empty")
    }
    print(
        f"SUMMARY SCANNED={scanned} references={len(references)} "
        f"PENDING_TRACK={len(pending)} "
        f"referenced_untracked={counts['referenced_untracked']} "
        f"tracked_reference_missing={counts['tracked_reference_missing']} "
        f"staged_empty={counts['staged_empty']} "
        f"unique_untracked_targets={unique_untracked}"
    )
    # 空集合与「没扫到」必须长得不一样：一个文件都没解析的审计不是「一致」，是盲的。
    if scanned == 0:
        print(
            "[FAIL] 扫描面为空：HEAD/index 里没有任何可审的 Rust / webui / verify.sh 源文件"
            "（路径不存在或集合为空），空集合不等于一致",
            file=sys.stderr,
        )
        return 1
    if fatal:
        print("[FAIL] tracked source is not self-consistent for a fresh checkout", file=sys.stderr)
        return 1
    tail = (
        f" (PENDING_TRACK={len(pending)}: present in worktree, not committed)"
        if pending else ""
    )
    print(f"[PASS] tracked source references are present and tracked{tail}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
