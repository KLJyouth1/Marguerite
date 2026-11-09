#!/usr/bin/env python3
"""Fail if an agent handbook volume outgrows 32 KiB, or if a shipped markdown file
carries the `$1`-path substitution scar.

Why this exists (axis 1: volume size)
-------------------------------------
`AGENTS.md` states the maintenance convention: "no volume should exceed 32 KiB --
split further by `###` when it does". That was prose, not a gate, so it rotted:
`docs/agents/04-gotchas.md` reached **127,636 bytes / 1,045 lines** with a single
`##` heading and 70 top-level entries under it, i.e. 4x the declared cap. A volume
that big is not just unreadable -- it is *silently truncated* when injected into an
agent's instruction budget, and the entries nearest the end (the newest, hardest-won
ones) are exactly the ones that get cut. Splitting it into
`docs/agents/gotchas/*.md` restored readability; this gate keeps the new layout from
drifting back, and it checks the whole `docs/agents/` tree recursively so a future
sub-directory inherits the limit automatically.

Why this exists (axis 2: `$1` path regression)
----------------------------------------------
A well-meaning `re.sub` cleanup once rewrote config paths in 18 files into literals
like `$1marguerite` -- a backreference that never expanded, published as documentation.
The damage was repaired by hand; the *regression* was not covered by anything, so the
same cleanup can re-break it tomorrow. This axis scans every tracked `*.md` for
`$1` glued to a path word and reports the file:line so the reader can open it.

Scope notes, deliberately conservative
-------------------------------------
* axis 1 covers `docs/agents/**/*.md` only. The repo-root `AGENTS.md` is the entry
  document and is currently ~160 KB by its own admission; it is reported as an
  `[INFO]` reading, never as a pass, so nobody mistakes its exclusion for compliance.
* axis 2 reads bytes and decodes with replacement: `$1marguerite` is pure ASCII, so it
  is visible regardless of the file's encoding. It intentionally does NOT try to be an
  encoding gate -- GBK mojibake that was re-saved as valid UTF-8 (the documented #4
  gotcha) passes strict decoding and needs a different signal.
* the file list comes from `git ls-files`, with `core.quotePath=false` so non-ASCII
  paths are emitted raw (default quoting would print them as `"\344\270\255..."` and
  the path would not be openable).
* an empty file list is a verification failure (exit 2), never a pass.

Exit codes
----------
0  every volume is under the cap AND no tracked markdown carries the scar
1  at least one violation (each is printed with its named reading)
2  could not verify (git unavailable, no tracked markdown, no volumes in scope)
"""

from __future__ import annotations

import re
import subprocess
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
VOLUME_ROOT = REPO_ROOT / "docs" / "agents"
LIMIT = 32768

# `$1` immediately followed by a path word: the signature of a backreference that was
# never expanded. Optional whitespace/separators are allowed because the scar also
# appears as `$1/marguerite` and `$1 .marguerite` in the wild.
PATH_WORDS = (
    "marguerite",
    "home",
    "workspace",
    "users",
    "administrator",
    "downloads",
    "documents",
)
SCAR = re.compile(
    r"\$1[ \t]{0,2}[/\\._-]?(?:" + "|".join(PATH_WORDS) + r")\b",
    re.IGNORECASE,
)


def run_git(args: list[str]) -> subprocess.CompletedProcess:
    return subprocess.run(
        ["git", "-c", "core.quotePath=false"] + args,
        cwd=REPO_ROOT,
        capture_output=True,
    )


def check_volumes(paths: list[Path]) -> tuple[int, int]:
    """Named reading per volume file. Returns (count, failures)."""
    count = 0
    bad = 0
    for p in sorted(paths):
        size = p.stat().st_size
        count += 1
        rel = p.relative_to(REPO_ROOT).as_posix()
        if size <= LIMIT:
            print(f"[PASS] volume-size {rel} bytes={size} limit={LIMIT}")
        else:
            print(f"[FAIL] volume-size {rel} bytes={size} limit={LIMIT} "
                  f"over={size - LIMIT} -- split this volume by topic, do not trim content")
            bad += 1
    return count, bad


def check_scar(names: list[str]) -> tuple[int, int, int]:
    """Scan tracked markdown for the `$1`-path scar. Returns (files, hits, failures)."""
    hits = 0
    for rel in sorted(names):
        path = REPO_ROOT / rel
        if not path.is_file():
            continue  # deleted in the worktree but still tracked: not this gate's job
        try:
            text = path.read_bytes().decode("utf-8", errors="replace")
        except OSError as exc:
            print(f"[FAIL] scar-scan {rel} unreadable: {exc.__class__.__name__}")
            hits += 1
            continue
        for lineno, line in enumerate(text.split("\n"), start=1):
            if SCAR.search(line):
                hits += 1
                print(f"[FAIL] path-substitution {rel}:{lineno} :: {line.strip()[:120]!r}")
    files_checked = sum(1 for rel in names if (REPO_ROOT / rel).is_file())
    return files_checked, hits, hits


def self_test() -> int:
    """Prove both axes can actually see their defect (a gate that cannot fail is not a gate)."""
    import shutil
    import tempfile

    scratch = Path(tempfile.mkdtemp(prefix="check-doc-size-selftest-"))
    print(f"[INFO] self-test scratch: {scratch}")
    try:
        big = scratch / "docs" / "agents" / "gotchas"
        big.mkdir(parents=True)
        oversize = big / "oversize.md"
        oversize.write_bytes(b"# t\n" + b"x" * (LIMIT + 1))
        undersize = big / "fine.md"
        undersize.write_text("# t\nok\n", encoding="utf-8")
        old_root = globals()["REPO_ROOT"]
        globals()["REPO_ROOT"] = scratch
        try:
            c, bad = check_volumes([oversize, undersize])
            r1 = "PASS" if (c == 2 and bad == 1) else "FAIL"
            print(f"[{r1}] self-test axis1: oversized volume detected ({bad}/2)")

            scar_dir = scratch / "docs"
            scar_dir.mkdir(parents=True, exist_ok=True)
            broken = scar_dir / "broken.md"
            broken.write_text("config lives at $1marguerite/config\n", encoding="utf-8")
            clean = scar_dir / "clean.md"
            clean.write_text("a laptop costs $1299 and revenue is $1.2M -- no path word\n"
                             "uses `lang.$1` in code, which is also fine\n", encoding="utf-8")
            names = [str(broken.relative_to(scratch)), str(clean.relative_to(scratch))]
            _, hits, _ = check_scar(names)
        finally:
            globals()["REPO_ROOT"] = old_root
        r2 = "PASS" if hits == 1 else "FAIL"
        print(f"[{r2}] self-test axis2: scar detected in 1 of 2 files, dollar amounts ignored")
        return 0 if (r1 == "PASS" and r2 == "PASS") else 1
    finally:
        shutil.rmtree(scratch, ignore_errors=True)


def main(argv: list[str]) -> int:
    if "--self-test" in argv:
        return self_test()

    bad_total = 0

    # ---- axis 1: volume size -------------------------------------------------
    if not VOLUME_ROOT.is_dir():
        print(f"[FAIL] could-not-verify {VOLUME_ROOT} is missing")
        print("SCANNED=0")
        return 2
    volumes = [p for p in VOLUME_ROOT.rglob("*.md") if p.is_file()]
    if not volumes:
        print("[FAIL] could-not-verify no markdown volumes under docs/agents/")
        print("SCANNED=0")
        return 2
    count, vol_bad = check_volumes(volumes)
    print(f"[INFO] volume-scope files={count} root=docs/agents/**/*.md "
          f"cap={LIMIT} bytes (recursive, so gotchas/*.md is covered)")
    entry = REPO_ROOT / "AGENTS.md"
    if entry.is_file():
        print(f"[INFO] entry-doc AGENTS.md bytes={entry.stat().st_size} "
              "scope=excluded-by-design (owned by the nav doc, not a volume)")
    bad_total += vol_bad
    if vol_bad == 0:
        print(f"[PASS] volume-size ALL {count} agent handbook files within 32 KiB")
    else:
        print(f"[FAIL] volume-size {vol_bad} of {count} agent handbook files over 32 KiB")

    # ---- axis 2: $1 + path word ---------------------------------------------
    proc = run_git(["ls-files", "-z", "*.md"])
    if proc.returncode != 0:
        print("[FAIL] could-not-verify git ls-files failed: "
              + proc.stderr.decode("utf-8", "replace").strip()[:200])
        print("SCANNED=0")
        return 2
    names = [n.decode("utf-8", "surrogateescape") for n in proc.stdout.split(b"\x00") if n]
    if not names:
        print("[FAIL] could-not-verify git ls-files returned no markdown -- not a pass")
        print("SCANNED=0")
        return 2
    files_checked, hits, scar_bad = check_scar(names)
    bad_total += scar_bad
    print(f"SCANNED={files_checked}")
    if files_checked == 0:
        print("[FAIL] path-substitution could-not-verify 0 readable files out of the listing")
        return 2
    if scar_bad == 0:
        print(f"[PASS] path-substitution scanned {files_checked} tracked .md, "
              f"no $1 glued to a path word "
              f"({'|'.join(PATH_WORDS[:3])}...)")
    else:
        print(f"[FAIL] path-substitution {hits} scar(s) left by a re.sub that never expanded")

    print()
    print("RESULT " + ("DOC_SIZE_GATE_OK" if bad_total == 0 else f"DOC_SIZE_GATE_FAILED violations={bad_total}"))
    return 0 if bad_total == 0 else 1


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
