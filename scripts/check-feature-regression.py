#!/usr/bin/env python3
"""check-feature-regression.py -- capability-registry ratchet (only-shrink needs approval).

Why this exists
---------------
`core/src/domain/capabilities.rs` is the single source of truth for what Marguerite
claims it can do. A `cap!` row that was once registered and later silently deleted
(or commented out / hidden behind a cfg) is a *feature regression*: the product
loses a capability nobody approved removing, and the loss is invisible because the
registry simply gets shorter. `check-capability-claims.py` proves the rows that
remain are honest; nothing proved that a row did not quietly vanish.

This guard freezes the cap-id set in `scripts/feature-regression-baseline.json` and
compares it against the registry on every run:

  * a baseline cap-id MISSING from the registry -> FAIL (unapproved regression),
    unless the removal was approved via `--update-baseline --reason ... --approved-by ...`;
  * a NEW cap-id (present now, absent from the baseline) -> allowed, with a hint to
    refresh the baseline (the ratchet only blocks shrink, never growth);
  * registry / baseline / parser missing or unparsable -> exit 2 (unmeasurable),
    which is NEVER reported as a pass. A parser that returns too few rows is treated
    as broken (exit 2), not as "every capability was deleted" (a false FAIL).

The cap-id parser is REUSED from `check-capability-claims.py` via importlib, not
re-implemented: two independent parsers over the same registry drift, and that drift
is the exact bug the governance chain exists to prevent (same rationale as
`check-gate-facts.py` reusing `check-readme-claims.py`'s dispatch parser).

Exit codes
----------
0  no baseline cap-id disappeared (additions are allowed)
1  at least one baseline cap-id is missing without an approved --update-baseline
2  could not measure (registry/baseline/parser missing or unparsable) -- never a pass
"""

from __future__ import annotations

import argparse
import importlib.util
import json
import sys
import tempfile
from datetime import datetime, timezone
from pathlib import Path

# Windows console code page is cp936; without this, Chinese failure reasons land as
# GBK bytes when redirected to a file while every downstream reader assumes UTF-8
# (AGENTS.md §4 has this exact trap). Reconfigure both streams.
if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")
    if hasattr(sys.stderr, "reconfigure"):
        sys.stderr.reconfigure(encoding="utf-8")

REPO_ROOT = Path(__file__).resolve().parent.parent
REGISTRY = REPO_ROOT / "core" / "src" / "domain" / "capabilities.rs"
BASELINE = REPO_ROOT / "scripts" / "feature-regression-baseline.json"
CAP_CLAIMS = REPO_ROOT / "scripts" / "check-capability-claims.py"
SCRIPT_REL = "scripts/check-feature-regression.py"
BASELINE_REL = "scripts/feature-regression-baseline.json"

# A registry that parses to fewer rows than this is treated as a broken parser /
# wrong file, i.e. unmeasurable (exit 2) -- never as a mass deletion. Mirrors the
# floor in check-capability-claims.py:main(). The real registry holds ~95 rows.
MIN_ROWS = 50

METHOD = (
    "cap-id set parsed by scripts/check-capability-claims.py:parse_capabilities() "
    "(reused via importlib, not re-implemented); frozen only-shrink ratchet baseline. "
    "A baseline id missing from the registry is an unapproved feature regression."
)


def fail(msg: str) -> None:
    print(f"  ! {msg}")


def load_parser():
    """Import check-capability-claims.py and return its module, or None (unmeasurable)."""
    if not CAP_CLAIMS.is_file():
        fail(f"missing parser source: scripts/check-capability-claims.py (reused by {SCRIPT_REL})")
        return None
    spec = importlib.util.spec_from_file_location("_cap_claims_feature_regression", CAP_CLAIMS)
    if spec is None or spec.loader is None:
        fail("cannot load scripts/check-capability-claims.py as a module")
        return None
    mod = importlib.util.module_from_spec(spec)
    try:
        spec.loader.exec_module(mod)
    except Exception as exc:  # noqa: BLE001 - any import failure means "unmeasurable"
        fail(f"importing the capability parser failed: {exc}")
        return None
    if not hasattr(mod, "parse_capabilities"):
        fail("parser module exposes no parse_capabilities()")
        return None
    return mod


def parse_ids(mod, text: str) -> tuple[set[str], int]:
    """(unique cap-id set, cap! row count) from registry text, via the reused parser."""
    caps = mod.parse_capabilities(text)
    ids = {c["id"] for c in caps if isinstance(c, dict) and c.get("id")}
    return ids, len(caps)


def current_ids() -> tuple[set[str] | None, int]:
    """Measure the real registry. (None, rows) means unmeasurable -> exit 2."""
    mod = load_parser()
    if mod is None:
        return None, 0
    if not REGISTRY.is_file():
        fail(f"registry not found: {REGISTRY.relative_to(REPO_ROOT).as_posix()}")
        return None, 0
    reader = getattr(mod, "read", None)
    text = reader(REGISTRY) if callable(reader) else REGISTRY.read_text(encoding="utf-8", errors="replace")
    ids, rows = parse_ids(mod, text)
    if rows < MIN_ROWS:
        fail(f"parsed only {rows} cap!() rows (< {MIN_ROWS}) -- parser broke or wrong file, not a pass")
        return None, rows
    return ids, rows


def load_baseline() -> dict | None:
    if not BASELINE.is_file():
        fail(
            f"missing baseline: {BASELINE_REL} -- freeze it with "
            "`--update-baseline --reason <why> --approved-by <who>`"
        )
        return None
    try:
        data = json.loads(BASELINE.read_text(encoding="utf-8"))
    except (OSError, json.JSONDecodeError) as exc:
        fail(f"{BASELINE_REL} is not valid JSON: {exc}")
        return None
    ids = data.get("cap_ids")
    if not isinstance(ids, list) or not all(isinstance(x, str) and x for x in ids):
        fail(f"{BASELINE_REL} must carry a `cap_ids` list of non-empty strings")
        return None
    if not ids:
        fail(f"{BASELINE_REL} `cap_ids` is empty -- nothing would be policed")
        return None
    return data


def regressions(base_ids: set[str], cur_ids: set[str]) -> tuple[list[str], list[str]]:
    """(removed, added) sorted. Removed = baseline ids no longer registered."""
    return sorted(base_ids - cur_ids), sorted(cur_ids - base_ids)


def run() -> int:
    baseline = load_baseline()
    if baseline is None:
        return 2
    base_ids = set(baseline["cap_ids"])
    cur_ids, rows = current_ids()
    if cur_ids is None:
        return 2
    removed, added = regressions(base_ids, cur_ids)
    print(
        f"baseline: {len(base_ids)} cap-ids (frozen {baseline.get('generated_at', '?')}, "
        f"source {baseline.get('source', '?')})"
    )
    print(f"registry: {rows} cap!() rows, {len(cur_ids)} unique cap-ids")
    if removed:
        print(f"RESULT FAIL removed={len(removed)} added={len(added)} (unapproved capability regression)")
        for cid in removed:
            fail(
                f"cap-id disappeared from capabilities.rs: {cid} -- restore it, or approve the "
                "removal via `--update-baseline --reason <why> --approved-by <who>`"
            )
        return 1
    if added:
        print(f"RESULT PASS removed=0 added={len(added)} (growth is allowed)")
        for cid in added:
            print(f"  + new cap-id (allowed): {cid}")
        print(
            "  hint: refresh the frozen baseline with "
            "`--update-baseline --reason <why> --approved-by <who>` so the new ids are protected too"
        )
        return 0
    print(f"RESULT PASS removed=0 added=0 cap_ids={len(cur_ids)} baseline==registry")
    return 0


def _now() -> str:
    return datetime.now(timezone.utc).astimezone().isoformat(timespec="seconds")


def update_baseline(reason: str | None, approved_by: str | None) -> int:
    """Re-freeze the baseline to the current registry. Requires explicit attribution.

    This is the ONLY sanctioned way to accept a removal: the reason and approver are
    recorded in the baseline's update_log so a shrink is never silent.
    """
    if not reason or not reason.strip():
        fail("--update-baseline requires --reason <why the change is approved>")
        return 1
    if not approved_by or not approved_by.strip():
        fail("--update-baseline requires --approved-by <who approved>")
        return 1
    cur_ids, rows = current_ids()
    if cur_ids is None:
        return 2
    old = load_baseline()
    old_ids = set(old["cap_ids"]) if old else set()
    removed, added = regressions(old_ids, cur_ids)
    now = _now()
    log = list(old.get("update_log", [])) if old else []
    log.append(
        {
            "at": now,
            "reason": reason.strip(),
            "approved_by": approved_by.strip(),
            "removed": removed,
            "added": added,
        }
    )
    data = {
        "schema": 1,
        "fact": "capability_registry_cap_ids",
        "generated_at": now,
        "source": "core/src/domain/capabilities.rs",
        "method": METHOD,
        "count": len(cur_ids),
        "cap_ids": sorted(cur_ids),
        "update_log": log,
    }
    BASELINE.write_text(json.dumps(data, ensure_ascii=False, indent=2) + "\n", encoding="utf-8")
    print(
        f"baseline updated: {len(cur_ids)} cap-ids (removed={len(removed)} added={len(added)}) "
        f"approved_by={approved_by.strip()}"
    )
    if removed:
        print(f"  approved removals: {', '.join(removed)}")
    if added:
        print(f"  newly frozen ids: {len(added)}")
    return 0


def _fixture_rows(n: int, start: int = 0) -> str:
    """n valid cap! rows in the real registry shape (6 args, maturity at index 5)."""
    return "\n".join(
        f'        cap!("fixture.cap{k}", "名称{k}", CapabilityGroup::CoreLoop, '
        f'CapabilityTier::Baseline, "fixture description number {k} long enough", Real),'
        for k in range(start, start + n)
    )


def self_test() -> int:
    """Prove the ratchet bites, end-to-end through the real run()/update_baseline().

    Pure tempdir + monkeypatched globals: never touches repository files. The parser
    is the REAL reused one, so this also proves the importlib reuse path works.
    """
    global REGISTRY, BASELINE
    mod = load_parser()
    if mod is None:
        print("SELFTEST FAIL: capability parser unavailable")
        return 1
    saved_reg, saved_base = REGISTRY, BASELINE
    tmp = Path(tempfile.mkdtemp(prefix="feature-regression-selftest-"))
    cases: list[tuple[str, int, int]] = []
    try:
        REGISTRY = tmp / "capabilities.rs"
        BASELINE = tmp / "feature-regression-baseline.json"

        # parser sanity: the fixture shape really yields the ids we think it does
        ids60, rows60 = parse_ids(mod, _fixture_rows(60))
        parser_ok = rows60 == 60 and ids60 == {f"fixture.cap{k}" for k in range(60)}
        print(f"  [{'PASS' if parser_ok else 'FAIL'}] reused parser extracts fixture cap-ids (rows={rows60})")
        if not parser_ok:
            print("SELFTEST FAIL: parser did not extract the fixture ids")
            return 1

        # 1. aligned: baseline == registry -> PASS
        REGISTRY.write_text(_fixture_rows(60), encoding="utf-8")
        update_baseline("selftest initial freeze", "trae-main")
        cases.append(("aligned: no removal -> PASS", run(), 0))

        # 2. one cap-id removed (drop fixture.cap59) -> FAIL
        REGISTRY.write_text(_fixture_rows(59), encoding="utf-8")
        cases.append(("one cap-id removed -> FAIL", run(), 1))

        # 3. one cap-id added -> PASS (growth allowed)
        REGISTRY.write_text(_fixture_rows(61), encoding="utf-8")
        cases.append(("one cap-id added -> PASS (allowed)", run(), 0))

        # 4. registry unparsable (0 rows) -> exit 2, never a false mass-deletion FAIL
        REGISTRY.write_text("// no cap! rows here\nfn broken() {}\n", encoding="utf-8")
        cases.append(("registry unparsable -> exit 2 (not a false FAIL)", run(), 2))

        # 5. baseline missing -> exit 2
        REGISTRY.write_text(_fixture_rows(60), encoding="utf-8")
        if BASELINE.is_file():
            BASELINE.unlink()
        cases.append(("baseline missing -> exit 2", run(), 2))

        # 6. --update-baseline without attribution -> rejected
        update_baseline("selftest re-freeze", "trae-main")  # restore a valid baseline
        cases.append(("update-baseline without reason/approved-by -> rejected", update_baseline("", ""), 1))
        cases.append(("update-baseline without approved-by -> rejected", update_baseline("why", None), 1))

        # 7. approved removal clears the regression (the sanctioned escape hatch)
        REGISTRY.write_text(_fixture_rows(59), encoding="utf-8")
        cases.append(("removal still red before approval", run(), 1))
        rc = update_baseline("retire fixture.cap59 (selftest)", "trae-main")
        cases.append(("approved --update-baseline writes baseline", rc, 0))
        cases.append(("after approved re-freeze -> PASS", run(), 0))

        bad = 0
        for name, got, want in cases:
            mark = "PASS" if got == want else "FAIL"
            if got != want:
                bad += 1
            print(f"  [{mark}] {name}: exit={got} expected={want}")
        print(f"SELFTEST {'PASS' if bad == 0 else 'FAIL'} cases={len(cases) + 1} mismatched={bad}")
        return 0 if bad == 0 else 1
    finally:
        REGISTRY, BASELINE = saved_reg, saved_base
        import shutil

        shutil.rmtree(tmp, ignore_errors=True)


def main() -> int:
    ap = argparse.ArgumentParser(description="capability-registry only-shrink ratchet")
    ap.add_argument("--self-test", action="store_true", help="prove the judgement bites on fixtures")
    ap.add_argument("--update-baseline", action="store_true", help="re-freeze baseline to current registry")
    ap.add_argument("--reason", default=None, help="why the baseline change is approved")
    ap.add_argument("--approved-by", default=None, help="who approved the baseline change")
    args = ap.parse_args()
    if args.self_test:
        return self_test()
    if args.update_baseline:
        return update_baseline(args.reason, args.approved_by)
    return run()


if __name__ == "__main__":
    sys.exit(main())