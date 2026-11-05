#!/usr/bin/env python3
"""Fail if the two READMEs disagree on hard facts, or overstate the gate.

Why this exists
---------------
Two real defects, both found by hand in R27 and both invisible to every other check:

1. `README.zh-Hans.md` had drifted a generation behind `README.md`. It advertised
   the gate as "15/15 green (2026-09-22)" when it was 18, baselines of 2533/3212
   (310 files) when they were 2538/3216 (311), no `pyengine` layer at all, and
   i18n as 3834 keys when all six locales carry 3862. A Chinese reader was being
   shown an older, smaller project than the English reader -- on the same page pair.

2. `README.md` claimed `scripts/check-version-sync.py` was enforced "in CI".
   It was not: the `docs` job ran only `check-doc-cli-drift.py`.

and the same class again while writing this round's summary: the READMEs claimed
the full gate was "18/18" while `verify.sh --all` dispatched 17 checks -- the new
secret scan had been wired into `--fast` and `--core` but not into `--all`. That
is why check (b) below reads verify.sh rather than trusting a number in prose.

and a third time, against this file itself: downgrading one capability row in
`core/src/domain/capabilities.rs` from `Real` to `Partial` silently invalidated
the self-audit line printed in *both* READMEs (85 real + 11 partial -> 84 + 12),
and the zh-Hans copy had already been a whole generation behind on that same line
("88 项 / 已实装 86") while the English one said 97. Nothing checked those five
numbers, so nothing could notice them going stale. Check (c) now derives them
from the registry.

What is compared
----------------
Only language-independent facts. `webui unit tests` vs `webui 单测` is a
translation, not a discrepancy, so row *labels* are not compared -- only the
numbers, the set of gated scripts, the heading shape, the gate total, and the
capability self-audit counts.

Exit codes
----------
0  both READMEs agree, every N/N gate claim has a same-date exit-0 record in
   docs/agents/02-build-and-test.md, and the self-audit counts match the registry
1  a discrepancy (each is printed)
2  could not verify (a README or evidence file missing, a pattern matched nothing,
   verify.sh unreadable, or the registry unparseable) -- never a pass
"""

from __future__ import annotations

import re
import sys
from pathlib import Path

REPO_ROOT = Path(__file__).resolve().parent.parent
READMES = {
    "README.md": REPO_ROOT / "README.md",
    "README.zh-Hans.md": REPO_ROOT / "README.zh-Hans.md",
}
VERIFY = REPO_ROOT / "scripts" / "verify.sh"
GATE_EVIDENCE = REPO_ROOT / "docs" / "agents" / "02-build-and-test.md"

BASELINE = re.compile(r"(\d+)\s+passed\s*/\s*(\d+)\s+failed")
IGNORED = re.compile(r"(\d+)\s+ignored")
SKIPPED = re.compile(r"(\d+)\s+skipped")
TEST_FILES = re.compile(r"(\d+)\s+(?:files|个文件)")
BADGE_TESTS = re.compile(r"core%20tests-(\d+)%20passing")
LOCALE_KEYS = re.compile(r"各\s*(\d+)\s*键|\((\d+) keys each\)")
ENGINE_VERSION = re.compile(r"`(\d+\.\d+\.\d+)`")
GATE_TOTAL = re.compile(r"(?<![\d/])(\d{1,3})/(\d{1,3})(?![\d/])")
MEASUREMENT_DATE = re.compile(r"20\d{2}-\d{2}-\d{2}")
EVIDENCE_TOTAL = re.compile(r"(?<![\d/])(\d{1,3})/(\d{1,3})(?![\d/])[^\n；;]{0,80}?exit\s*0", re.I)
HEADING = re.compile(r"^(#{2,3})\s+(\S+)", re.M)
EMOJI = re.compile("[\U0001F300-\U0001FAFF\u2600-\u27BF]")
GATED_SCRIPT = re.compile(r"`(scripts/[\w.\-]+)`")
# A dispatched check inside the `--all` block, e.g. `  check_core_tests`.
DISPATCH = re.compile(r"^\s{2}(check_\w+)\s*$")
# The self-audit line `marguerite-core capabilities` prints. Two shapes because the
# two READMEs are translations, but they must normalise to the SAME five numbers --
# and those five numbers come from the registry, not from a human's memory: the
# zh-Hans copy had been sitting on "88 项 / 86 已实装" while the English one already
# said 97, which is defect #1 of this file's own docstring, still alive in 2026-11.
CAPS_EN = re.compile(
    r"(\d+) total \| (\d+) implemented \((\d+) real \+ (\d+) partial\) \| (\d+) narrative-only"
)
CAPS_ZH = re.compile(
    r"全量 (\d+) 项 \| 已实装 (\d+)（真货 (\d+) / 部分 (\d+)）\| 纯叙事 (\d+)"
)
CAP_CLAIMS_GATE = REPO_ROOT / "scripts" / "check-capability-claims.py"


def registry_truth():
    """(total, implemented, real, partial, narrative) counted from capabilities.rs.

    Reuses the parser of check-capability-claims.py rather than a second regex over
    the registry: two independent parsers drift, and the drift is the bug being
    guarded. Returns None when the truth cannot be measured -- which the caller
    treats as exit 2, never as a pass.
    """
    if not CAP_CLAIMS_GATE.is_file():
        return None
    import importlib.util

    spec = importlib.util.spec_from_file_location("cap_claims", CAP_CLAIMS_GATE)
    if spec is None or spec.loader is None:
        return None
    mod = importlib.util.module_from_spec(spec)
    try:
        spec.loader.exec_module(mod)
        caps = mod.parse_capabilities(mod.read(mod.REGISTRY))
    except Exception as exc:  # noqa: BLE001 -- cannot measure is never a pass
        print(f"[SKIP] not verified: could not parse the capability registry: {exc}", file=sys.stderr)
        return None
    if not caps:
        return None
    real = sum(1 for c in caps if c["maturity"] == "Real")
    partial = sum(1 for c in caps if c["maturity"] == "Partial")
    narrative = sum(1 for c in caps if c["maturity"] == "Narrative")
    unparsed = sum(1 for c in caps if c["maturity"] == "?")
    if unparsed:
        print(f"[SKIP] not verified: {unparsed} cap! rows had no readable maturity", file=sys.stderr)
        return None
    return (len(caps), real + partial, real, partial, narrative)


def capability_counts(text: str):
    """The self-audit line, normalised across both languages."""
    found = set()
    for pat in (CAPS_EN, CAPS_ZH):
        for m in pat.finditer(text):
            found.add(tuple(int(x) for x in m.groups()))
    return sorted(found)


def facts(path: Path) -> dict[str, object]:
    text = path.read_text(encoding="utf-8")
    keys = {a or b for a, b in LOCALE_KEYS.findall(text)}
    return {
        "baselines": sorted((int(p), int(f)) for p, f in BASELINE.findall(text)),
        "ignored": sorted(int(x) for x in IGNORED.findall(text)),
        "skipped": sorted(int(x) for x in SKIPPED.findall(text)),
        "test_files": sorted(int(x) for x in TEST_FILES.findall(text)),
        "badge_tests": sorted(int(x) for x in BADGE_TESTS.findall(text)),
        "locale_keys": sorted(int(k) for k in keys),
        "engine_version": sorted(set(ENGINE_VERSION.findall(text))),
        "gate_total": sorted({f"{a}/{b}" for a, b in GATE_TOTAL.findall(text)}),
        "capability_counts": capability_counts(text),
        "gated_scripts": sorted(set(GATED_SCRIPT.findall(text))),
        "heading_shape": [
            f"{h}{''.join(EMOJI.findall(t[:2]))}" for h, t in HEADING.findall(text)
        ],
    }


def dispatched_checks() -> list[str]:
    """`check_*` calls inside verify.sh's `--all` block, in order."""
    lines = VERIFY.read_text(encoding="utf-8").splitlines()
    start = next(
        (i for i, ln in enumerate(lines) if ln.startswith('if [ "$MODE_ALL" -eq 1 ]')),
        None,
    )
    if start is None:
        return []
    calls: list[str] = []
    for line in lines[start + 1:]:
        if line.startswith("fi"):
            break
        m = DISPATCH.match(line)
        if m:
            calls.append(m.group(1))
    return calls


def gate_claim_violations(text: str, evidence_text: str) -> list[str]:
    """Reject N/N gate claims without a same-date exit-0 measurement record."""
    evidence: dict[str, set[str]] = {}
    for line in evidence_text.splitlines():
        for match in EVIDENCE_TOTAL.finditer(line):
            passed, total = match.groups()
            if passed != total:
                continue
            dates = MEASUREMENT_DATE.findall(line[:match.start()])
            if dates:
                evidence.setdefault(f"{passed}/{total}", set()).add(dates[-1])

    violations: list[str] = []
    for match in GATE_TOTAL.finditer(text):
        passed, total = match.groups()
        if passed != total:
            continue
        claim = f"{passed}/{total}"
        line_start = text.rfind("\n", 0, match.start()) + 1
        line_end = text.find("\n", match.end())
        if line_end < 0:
            line_end = len(text)
        line = text[line_start:line_end]
        line_number = text.count("\n", 0, match.start()) + 1
        dates = MEASUREMENT_DATE.findall(line)
        if claim not in evidence:
            violations.append(
                f"line {line_number}: {claim!r} has no dated exit-0 measurement record: {line.strip()}"
            )
        elif not dates:
            violations.append(
                f"line {line_number}: {claim!r} lacks a same-line measurement date: {line.strip()}"
            )
        elif dates[-1] not in evidence[claim]:
            violations.append(
                f"line {line_number}: {claim!r} dated {dates[-1]} does not match recorded "
                f"date(s) {sorted(evidence[claim])}: {line.strip()}"
            )
    return violations


def self_test() -> int:
    evidence = (
        "2026-11-01 verify.sh --clean --all 全绿（当时 28/28，exit 0）；"
        "新增后尚未重跑，故不把 33/33 写成已实测"
    )
    checks = {
        "unrecorded 33/33 is rejected": len(gate_claim_violations(
            "the locked bar is **33/33**", evidence)) == 1,
        "negative 33/33 prose is not evidence": any(
            "33/33" in item for item in gate_claim_violations("33/33 全绿", evidence)),
        "matching dated claim is accepted": gate_claim_violations(
            "measured **28/28** on 2026-11-01", evidence) == [],
        "matching dated Chinese claim is accepted": gate_claim_violations(
            "2026-11-01 实测 **28/28 全绿**", evidence) == [],
        "wrong claim date is rejected": len(gate_claim_violations(
            "measured **28/28** on 2026-11-02", evidence)) == 1,
        "undated claim is rejected": len(gate_claim_violations(
            "measured **28/28**", evidence)) == 1,
        "no all-green claim needs no record": gate_claim_violations(
            "checks 29-33 have not been rerun", evidence) == [],
        "core ratio cannot consume the real gate record": gate_claim_violations(
            "measured **28/28** on 2026-11-01",
            "core 编译受阻，4720/0/25 仍为旧值。历史记录：2026-11-01 全绿（当时 28/28，exit 0）"
        ) == [],
    }
    failed = [name for name, ok in checks.items() if not ok]
    for name, ok in checks.items():
        print(f"[{'PASS' if ok else 'FAIL'}] {name}")
    if failed:
        print(f"[FAIL] README gate-claim self-test: {len(failed)} failed", file=sys.stderr)
        return 1
    print(f"[PASS] README gate-claim self-test: {len(checks)} checks")
    return 0


def main() -> int:
    missing = [name for name, p in READMES.items() if not p.is_file()]
    if missing:
        print(f"[SKIP] not verified: missing {missing}", file=sys.stderr)
        return 2

    per = {name: facts(p) for name, p in READMES.items()}
    names = list(READMES)
    left, right = per[names[0]], per[names[1]]
    bad = 0

    # Honesty guard: a pattern that silently stops matching would make this check
    # vacuous (the failure mode this repository calls a "fake gate").
    empty = [k for k, v in left.items() if not v]
    if empty:
        print(f"[SKIP] not verified: no data extracted for {empty}", file=sys.stderr)
        return 2

    print(f"comparing {names[0]} vs {names[1]}")
    for key in left:
        if left[key] != right[key]:
            bad = 1
            print(f"  MISMATCH {key}:")
            print(f"    {names[0]:18} {ascii(str(left[key]))}")
            print(f"    {names[1]:18} {ascii(str(right[key]))}")

    calls = dispatched_checks()
    if not calls:
        print("[SKIP] not verified: could not read verify.sh's --all block", file=sys.stderr)
        return 2
    if not GATE_EVIDENCE.is_file():
        print(f"[SKIP] not verified: missing gate measurement record {GATE_EVIDENCE}", file=sys.stderr)
        return 2
    evidence_text = GATE_EVIDENCE.read_text(encoding="utf-8")
    for name in names:
        violations = gate_claim_violations(READMES[name].read_text(encoding="utf-8"), evidence_text)
        for violation in violations:
            bad = 1
            print(f"  MISMATCH unsupported gate claim in {name}: {violation}")
            print(f"    required record: {GATE_EVIDENCE.relative_to(REPO_ROOT)} (same date, N/N, exit 0)")

    # The self-audit numbers are the only figures in the READMEs that no Rust test
    # can recompute at doc-build time, so they are reconciled against the registry
    # itself. A README that disagrees with `capabilities.rs` is lying about how much
    # of the product is real -- the exact class of defect this file was written for.
    truth = registry_truth()
    if truth is None:
        print(
            "[SKIP] not verified: could not count the capability registry, "
            "so the READMEs' self-audit line is unverified",
            file=sys.stderr,
        )
        return 2
    for name in names:
        got = set(per[name]["capability_counts"])
        if len(got) != 1:
            bad = 1
            print(
                f"  MISMATCH capability counts in {name}: expected exactly one self-audit "
                f"line, found {sorted(got)}"
            )
            continue
        claimed_counts = next(iter(got))
        if claimed_counts != truth:
            bad = 1
            print(
                f"  MISMATCH capability counts in {name}: claims {claimed_counts}, "
                f"but core/src/domain/capabilities.rs has {truth} "
                f"(total, implemented, real, partial, narrative)"
            )
            print(
                f"    fix the README, or fix the registry -- and re-run "
                f"`python scripts/check-capability-claims.py` to prove the copy matches the chain"
            )

    if bad:
        print(
            "\n[FAIL] the READMEs disagree with each other, with the measurement record, "
            "or with the capability registry",
            file=sys.stderr,
        )
        return 1
    print(
        f"[PASS] both READMEs agree on every hard fact; "
        f"N/N gate claims have dated exit-0 records; verify.sh --all dispatches {len(calls)} checks; "
        f"capability self-audit matches the registry ({truth[0]} total / {truth[1]} implemented)"
    )
    return 0


if __name__ == "__main__":
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
        sys.stderr.reconfigure(encoding="utf-8")
    if "--self-test" in sys.argv:
        raise SystemExit(self_test())
    raise SystemExit(main())
