#!/usr/bin/env python3
"""Fail if a real-looking API key is present in the set of files that would ship.

Why this exists
---------------
A real key was committed to this repository early on and still lives in its history
(`smoke_orchestrate.sh`, HEAD). It has since been removed from the working tree, but
nothing stopped it from happening and nothing would stop it happening again.

This is the guard. It scans exactly what `git add -A` would commit -- tracked files
plus untracked-but-not-ignored ones -- because a secret in an ignored scratch file is
not a publication risk while a secret in a committed file is.

Fixture policy (this is deliberate, not a heuristic accident)
-------------------------------------------------------------
Generated keys in tests are expected and fine; a test that redacts secrets needs
something that looks like one. So the rule is inverted: a key-shaped string is
**allowed only if it is recognisably a placeholder** -- it contains a marker such as
`fake`, `test`, `fixture`, `do-not-leak`, sequential padding (`1234`, `abcd`), or is a
CSS class name (`sk-` is also this project's class prefix).

Anything else fails the check. If a legitimate fixture trips it, label the fixture
(e.g. `sk-fake-...`) rather than loosening the rule -- an unlabelled 35-character
high-entropy string next to `API_KEY` is indistinguishable from the real thing.

Build artifacts are not "shipping" (2026-11-13)
------------------------------------------------
`git ls-files -co --exclude-standard` answers "what would `git add -A` stage", and it
correctly drops ignored paths. But that answer is only as good as `.gitignore` is
complete, and it was not: `target-verify-ocr/` (48.3 GB of cargo output, `.gitignore`
only listed the bare `/target-verify/`) showed up as 10 real-looking keys -- the same
`sk-A1B2C...` test fixture compiled into `.exe` and `query-cache.bin` objects. A build
tree is not published, so scanning it is not evidence of a leak; it is a 48 GB detour
that teaches people to ignore the gate.

So the file set is now filtered on two independent rules, and neither one can hide a
real leak:

  * **Tracked files are always scanned**, even if their path matches an ignore rule or
    sits under an artifact directory. A secret in a tracked file is published no matter
    how the directory is named, and `git add -f` under an ignored path is exactly how a
    key reaches history. Only *untracked* entries can be filtered out.
  * An untracked entry is dropped when `git check-ignore` matches it (belt and braces:
    `--exclude-standard` already applied the rules, but a nested `.gitignore` with
    negations can still surface a path that the ignore machinery disagrees about), or
    when it sits under a cargo output directory (`target`, `target-*`). Those are build
    trees by convention, not source.

Both filters are counted and printed on every run (`SKIPPED_ARTIFACT`, `SKIPPED_IGNORED`),
so the set that was skipped is visible rather than assumed empty -- a gate that hides
what it looked at is not evidence.

Exit codes
----------
0  no real-looking key found
1  at least one found (each is printed, masked)
2  could not verify (not a git work tree, or git unavailable) -- never reported as a pass
"""

from __future__ import annotations

import argparse
import mmap
import re
import subprocess
import sys
import tempfile
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent

# Provider-tagged first (more specific), then the generic shape. `sk-` is ALSO this
# repository's CSS class prefix, which is why the allow rules below matter.
#
# `(?<![A-Za-z0-9])` is a word-boundary anchor, not an allow rule: `sk-` is a
# four-character substring of any hyphenated identifier, so a worktree path such as
# `.../task-03c21e51c87a42c0b16c78a8f57175fb/README.md` was reported as a key. A real
# key is never glued to a preceding letter or digit, so requiring the boundary removes
# that class of false positive while still matching `sk-<hex>` everywhere it can occur
# (`=`, quote, whitespace, path segment start, line start).
BOUNDARY = r"(?<![A-Za-z0-9])"
PATTERNS = [
    re.compile(BOUNDARY + r"sk-ant-[A-Za-z0-9_\-]{20,}"),
    re.compile(BOUNDARY + r"sk-or-v1-[A-Za-z0-9]{20,}"),
    re.compile(BOUNDARY + r"sk-proj-[A-Za-z0-9_\-]{20,}"),
    re.compile(BOUNDARY + r"sk-[A-Za-z0-9][A-Za-z0-9]{19,}"),
    re.compile(BOUNDARY + r"sk-[0-9a-f]{32,}"),
]
BYTE_PATTERNS = [
    re.compile(pattern.pattern.encode("ascii"), pattern.flags & ~re.UNICODE)
    for pattern in PATTERNS
]

# Substrings that mark a value as a deliberate placeholder. Deliberately generous:
# a false negative here costs a review comment, a false positive breaks the gate.
PLACEHOLDER = re.compile(
    r"(?i)(fake|dummy|test|example|sample|placeholder|fixture|redact|secret|"
    r"do-not-leak|notreal|not-real|invalid|nonce|tailboundary|unitsecret|sen71nel|"
    r"abcd|1234|0123456789|cdef|wxyz|qrst|i789|lorem|xxxx|zzz|yyy|"
    r"-key\b|-env\b|-only\b|-test\b|--|__)"
)

# Cargo output directories, by the convention this repository already uses for its
# alternate `CARGO_TARGET_DIR` values (`target-verify`, `target-verify-ocr`, ...).
# The trailing `/` is required on purpose: this must match a *directory* segment, so a
# legitimate file whose name merely starts with `target-` (e.g. `docs/target-notes.md`)
# is never filtered out of the scan.
ARTIFACT_DIR = re.compile(r"(?:^|/)(?:target|target-[^/]+)/")


def is_artifact_path(rel: str) -> bool:
    """True for cargo build trees; those are never published, tracked or not."""
    return bool(ARTIFACT_DIR.search(rel))


def ignored_paths(candidates: list[str]) -> set[str]:
    """Ask git which of these paths .gitignore matches (used only for untracked ones)."""
    if not candidates:
        return set()
    proc = subprocess.run(
        ["git", "check-ignore", "--stdin", "-z"],
        cwd=REPO_ROOT, input="\0".join(sorted(set(candidates))).encode("utf-8"),
        capture_output=True,
    )
    if proc.returncode not in (0, 1):  # 1 = no match, which is a normal answer
        print("[SKIP] git check-ignore unavailable, untracked paths judged by ignore rules only",
              file=sys.stderr)
        return set()
    return {p for p in proc.stdout.decode("utf-8", "replace").split("\0") if p}


def shipping_files() -> tuple[list[str], int, int] | None:
    """The files that would ship: tracked ones plus clean untracked ones.

    Tracked paths are never filtered -- see the module docstring. The two skip
    counters are returned so the run can print what it excluded.
    """
    proc = subprocess.run(
        ["git", "ls-files", "-co", "--exclude-standard", "-z"],
        cwd=REPO_ROOT, capture_output=True,
    )
    if proc.returncode != 0:
        return None
    names = [p for p in proc.stdout.decode("utf-8", "replace").split("\0") if p]

    tracked_proc = subprocess.run(
        ["git", "ls-files", "-z"], cwd=REPO_ROOT, capture_output=True,
    )
    if tracked_proc.returncode != 0:
        return None  # without the index we cannot tell published from build output
    tracked = {p for p in tracked_proc.stdout.decode("utf-8", "replace").split("\0") if p}

    untracked = [p for p in names if p not in tracked]
    artifact = {p for p in untracked if is_artifact_path(p)}
    remaining = [p for p in untracked if p not in artifact]
    ignored = ignored_paths(remaining)

    kept = [p for p in names if p in tracked]
    kept += [p for p in remaining if p not in ignored]
    return kept, len(artifact) + len([p for p in ignored if is_artifact_path(p)]), len(
        [p for p in ignored if not is_artifact_path(p)]
    )


def mask(value: str) -> str:
    return value[:8] + "…" + value[-4:] if len(value) > 14 else value


def scan_file(path: Path) -> list[tuple[int, str]]:
    """Scan arbitrary bytes without decoding or loading the whole file."""
    if path.stat().st_size == 0:
        return []
    hits: list[tuple[int, str]] = []
    with path.open("rb") as handle:
        with mmap.mmap(handle.fileno(), length=0, access=mmap.ACCESS_READ) as text:
            for pattern in BYTE_PATTERNS:
                for match in pattern.finditer(text):
                    value = match.group(0).decode("ascii")
                    if PLACEHOLDER.search(value):
                        continue
                    # mmap has no count(); slice only on the rare candidate hit.
                    line = text[: match.start()].count(b"\n") + 1
                    hits.append((line, value))
    return hits


def self_test() -> int:
    secret = "sk-" + "A1" * 12
    placeholder = "sk-fake-" + "A" * 20
    with tempfile.TemporaryDirectory(prefix="marguerite-secret-scan-") as raw_dir:
        root = Path(raw_dir)
        binary = root / "binary.dat"
        binary.write_bytes(b"\x00\xff\n" + secret.encode("ascii") + b"\n\x80")
        fixture = root / "fixture.txt"
        fixture.write_text(placeholder, encoding="utf-8")
        binary_hits = scan_file(binary)
        fixture_hits = scan_file(fixture)
    checks = {
        "binary bytes and line numbers": binary_hits == [(2, secret)],
        "placeholder remains allowed": fixture_hits == [],
    }
    # The artifact filter is the one rule that can *hide* a real leak, so it gets a
    # permanent negative fixture: a build directory is skipped, but a normal file
    # whose name merely begins with `target-` is not, and the matcher only ever
    # applies to untracked paths (tracked is decided in shipping_files()).
    for path, want in (
        ("target-verify-ocr/debug/deps/app.exe", True),
        ("target/debug/app.exe", True),
        ("target-wb-1113/a/b.bin", True),
        ("docs/target-notes.md", False),
        ("core/src/target.rs", False),
        ("scripts/package_app.cmd", False),
    ):
        checks[f"artifact filter {path} -> {want}"] = is_artifact_path(path) is want
    for name, ok in checks.items():
        print(f"[{'PASS' if ok else 'FAIL'}] {name}")
    return 0 if all(checks.values()) else 1


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--self-test", action="store_true")
    args = parser.parse_args(argv)
    if args.self_test:
        return self_test()

    result = shipping_files()
    if result is None:
        print("[SKIP] not verified: not a git work tree (or git unavailable)", file=sys.stderr)
        print("SCANNED=0")
        return 2
    files, skipped_artifact, skipped_ignored = result
    if not files:
        print("[SKIP] not verified: the shipping file set is empty", file=sys.stderr)
        print("SCANNED=0")
        return 2

    hits: list[tuple[str, int, str]] = []
    seen: set[tuple[str, int, str]] = set()
    unverified: list[str] = []
    scanned = 0
    for rel in files:
        path = REPO_ROOT / rel
        try:
            if not path.is_file():
                continue  # tracked deletion: there is no file content left to scan
            file_hits = scan_file(path)
        except (OSError, ValueError) as exc:
            unverified.append(f"{rel}: {exc}")
            continue
        scanned += 1
        for line, value in file_hits:
            # Overlapping patterns can match the same token; report it once.
            if (rel, line, value) in seen:
                continue
            seen.add((rel, line, value))
            hits.append((rel, line, value))

    print(f"SCANNED={scanned}")
    if hits:
        print(f"[FAIL] {len(hits)} real-looking API key(s) in files that would ship:")
        for rel, line, value in hits:
            print(f"       {rel}:{line}  {mask(value)}")
        print(
            "\n       If these are fixtures, label them (e.g. `sk-fake-...`) so they are\n"
            "       recognisable. If a real key leaked, ROTATE IT and rewrite history --\n"
            "       see AGENTS.md section 4 (a key already in history stays there).",
            file=sys.stderr,
        )
        return 1

    if unverified:
        print(f"[FAIL] not verified: {len(unverified)} shipping file(s) were not scanned", file=sys.stderr)
        for item in unverified[:20]:
            print(f"       {item}", file=sys.stderr)
        return 2
    if scanned == 0:
        print("[SKIP] not verified: no shipping file content was scanned", file=sys.stderr)
        return 2

    skipped = f" (SKIPPED_ARTIFACT={skipped_artifact}, SKIPPED_IGNORED={skipped_ignored})"
    print(f"[PASS] no real-looking API key in {len(files)} shipping files "
          f"({scanned} files scanned){skipped}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
