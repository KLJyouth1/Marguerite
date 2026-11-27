#!/usr/bin/env python3
"""check-gate-facts.py -- hold every "the gate dispatches N checks" claim to one ledger.

Why this exists
---------------
Three lines of evidence reported three different sizes for the same gate: 52 / 54 / 55.
All three were "true" in their own way -- one was a stale snapshot, one was a recount,
one counted a not-yet-wired guard. A count that lives in prose is not a fact, it is a
rumour with a date attached.

Fix: the number lives in exactly one machine-readable ledger (`scripts/gate-facts.json`)
and is *recomputed* from `scripts/verify.sh` on every run. Documents do not get to
assert it independently; they only get to restate it, and this script checks that they
restate the same number.

What it blocks (both directions, as required):
  * change `verify.sh` (add/remove a dispatch) without updating the ledger  -> red
  * change the ledger without changing `verify.sh`                          -> red
  * change a document's number without updating the ledger                  -> red
  * delete/rewrite a document's claim sentence so the pattern no longer hits -> red
    (silence is not agreement: a removed claim is a lost fact, not a passing one)

The dispatch truth is NOT re-derived here: it is imported from
`scripts/check-readme-claims.py`, which already owns that parser. Two independent
parsers over the same file would drift, and that drift is the bug being guarded.

Exit codes: 0 = every claim matches the ledger and the ledger matches verify.sh;
            1 = at least one claim drifted; 2 = the fact cannot be measured at all
            (missing ledger / unparsable verify.sh). 2 is never reported as a pass.
"""

from __future__ import annotations

import importlib.util
import json
import re
import sys
from pathlib import Path

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

REPO_ROOT = Path(__file__).resolve().parent.parent
FACTS = REPO_ROOT / "scripts" / "gate-facts.json"
VERIFY = REPO_ROOT / "scripts" / "verify.sh"
CLAIMS_MODULE = REPO_ROOT / "scripts" / "check-readme-claims.py"

# The guard that keeps this file honest must itself be dispatched, or the ledger could
# be "enforced" by a script nobody runs.
SELF_DISPATCH = "check_gate_facts"


def fail(msg: str) -> None:
    print(f"  ! {msg}")


def load_dispatch_names() -> list[str] | None:
    """Reuse the single existing parser for `verify.sh`'s `--all` block."""
    if not CLAIMS_MODULE.is_file():
        fail(f"missing parser source: {CLAIMS_MODULE.relative_to(REPO_ROOT)}")
        return None
    spec = importlib.util.spec_from_file_location("_readme_claims", CLAIMS_MODULE)
    if spec is None or spec.loader is None:
        fail("cannot load scripts/check-readme-claims.py as a module")
        return None
    mod = importlib.util.module_from_spec(spec)
    try:
        spec.loader.exec_module(mod)
    except Exception as exc:  # noqa: BLE001 - any import failure means "unmeasurable"
        fail(f"importing the dispatch parser failed: {exc}")
        return None
    names = mod.dispatched_checks()
    if not names:
        fail("dispatched_checks() returned nothing -- the `--all` block moved or vanished")
        return None
    return names


def load_facts() -> dict | None:
    if not FACTS.is_file():
        fail("missing ledger: scripts/gate-facts.json")
        return None
    try:
        data = json.loads(FACTS.read_text(encoding="utf-8"))
    except json.JSONDecodeError as exc:
        fail(f"scripts/gate-facts.json is not valid JSON: {exc}")
        return None
    for key in ("schema", "fact", "value", "measured_at", "source", "declarations"):
        if key not in data:
            fail(f"scripts/gate-facts.json is missing key `{key}`")
            return None
    if not isinstance(data["value"], int) or data["value"] <= 0:
        fail("scripts/gate-facts.json `value` must be a positive integer")
        return None
    if not data["declarations"]:
        fail("scripts/gate-facts.json declares no claim sites -- nothing would be policed")
        return None
    return data


def check_declarations(value: int, declarations: list[dict]) -> list[str]:
    problems: list[str] = []
    for decl in declarations:
        rel = decl.get("path", "")
        pattern = decl.get("pattern", "")
        if not rel or not pattern:
            problems.append("declaration without `path`/`pattern`")
            continue
        target = REPO_ROOT / rel
        if not target.is_file():
            problems.append(f"{rel}: file does not exist")
            continue
        try:
            text = target.read_text(encoding="utf-8", errors="replace")
        except OSError as exc:
            problems.append(f"{rel}: unreadable ({exc})")
            continue
        try:
            hits = re.findall(pattern, text)
        except re.error as exc:
            problems.append(f"{rel}: bad pattern ({exc})")
            continue
        if not hits:
            problems.append(
                f"{rel}: claim sentence not found (pattern `{pattern}`) -- "
                "a removed claim is a lost fact, not a passing one"
            )
            continue
        if len(hits) > 1:
            problems.append(f"{rel}: claim appears {len(hits)} times -- ambiguous, keep one")
            continue
        stated = hits[0]
        if int(stated) != value:
            problems.append(f"{rel}: says {stated}, ledger says {value}")
        else:
            print(f"  ok {rel}: states {stated}")
    return problems


def run() -> int:
    facts = load_facts()
    if facts is None:
        return 2
    names = load_dispatch_names()
    if names is None:
        return 2

    value = facts["value"]
    actual = len(names)
    print(f"ledger: {facts['fact']} = {value} (measured {facts['measured_at']}, source {facts['source']})")
    print(f"verify.sh --all: {actual} dispatched checks")

    problems: list[str] = []
    if actual != value:
        problems.append(
            f"ledger says {value} but scripts/verify.sh dispatches {actual} "
            "(update scripts/gate-facts.json and every claim site together)"
        )
    if SELF_DISPATCH not in names:
        problems.append(
            f"`{SELF_DISPATCH}` is not dispatched in verify.sh's `--all` block -- "
            "the guard would be checking a number nobody enforces"
        )

    problems.extend(check_declarations(value, facts["declarations"]))

    if problems:
        print(f"RESULT FAIL problems={len(problems)}")
        for p in problems:
            fail(p)
        return 1

    print(
        f"RESULT PASS dispatched={actual} declarations={len(facts['declarations'])} "
        "ledger == verify.sh == every document"
    )
    return 0


def self_test() -> int:
    """Prove the judgement actually bites, on throwaway fixtures."""
    import shutil
    import tempfile

    global REPO_ROOT, FACTS, VERIFY, CLAIMS_MODULE

    src_verify = (REPO_ROOT / "scripts" / "verify.sh").read_text(encoding="utf-8")
    src_parser = (REPO_ROOT / "scripts" / "check-readme-claims.py").read_text(encoding="utf-8")
    src_facts = json.loads(FACTS.read_text(encoding="utf-8"))

    tmp = Path(tempfile.mkdtemp(prefix="gate-facts-selftest-"))
    try:
        (tmp / "scripts").mkdir(parents=True)
        (tmp / "scripts" / "verify.sh").write_text(src_verify, encoding="utf-8")
        (tmp / "scripts" / "check-readme-claims.py").write_text(src_parser, encoding="utf-8")

        REPO_ROOT, FACTS, VERIFY, CLAIMS_MODULE = (
            tmp,
            tmp / "scripts" / "gate-facts.json",
            tmp / "scripts" / "verify.sh",
            tmp / "scripts" / "check-readme-claims.py",
        )

        # 夹具的对账数字由脚本自己重算，不写死 —— 写死的常量每加一道检查就过期，
        # 「aligned fixtures」会变成假红，把自检本身变成噪声。
        n = len(load_dispatch_names() or [])

        doc = tmp / "DOC.md"
        doc.write_text(f"the gate dispatches **{n} checks**\n", encoding="utf-8")

        facts = dict(src_facts)
        facts["value"] = n
        facts["declarations"] = [{"path": "DOC.md", "pattern": r"\*\*(\d+) checks\*\*"}]
        (tmp / "scripts" / "gate-facts.json").write_text(json.dumps(facts), encoding="utf-8")

        cases: list[tuple[str, int]] = []

        # 1. everything aligned -> green
        cases.append(("aligned fixtures", run()))

        # 2. document drifted, ledger + script untouched -> red
        doc.write_text("the gate dispatches **53 checks**\n", encoding="utf-8")
        cases.append(("document renumbered alone", run()))
        doc.write_text(f"the gate dispatches **{n} checks**\n", encoding="utf-8")

        # 3. ledger drifted, document + script untouched -> red
        f2 = dict(facts); f2["value"] = n + 1
        FACTS.write_text(json.dumps(f2), encoding="utf-8")
        cases.append(("ledger renumbered alone", run()))
        FACTS.write_text(json.dumps(facts), encoding="utf-8")

        # 4. script gained a dispatch, ledger + document untouched -> red
        VERIFY.write_text(
            src_verify.replace(
                "  check_change_ownership\n",
                "  check_change_ownership\n  check_brand_new_guard\n",
            ),
            encoding="utf-8",
        )
        cases.append(("verify.sh gained a dispatch alone", run()))
        VERIFY.write_text(src_verify, encoding="utf-8")

        # 5. claim sentence deleted -> red (silence is not agreement)
        doc.write_text("the gate dispatches without a number\n", encoding="utf-8")
        cases.append(("claim sentence removed", run()))
        doc.write_text(f"the gate dispatches **{n} checks**\n", encoding="utf-8")

        # 6. ledger without a self-dispatch -> the fixture verify.sh does carry it, so
        #    instead delete the guard's own dispatch from the script.
        VERIFY.write_text(
            src_verify.replace("  check_gate_facts\n", ""),
            encoding="utf-8",
        )
        cases.append(("self dispatch removed", run()))
        VERIFY.write_text(src_verify, encoding="utf-8")

        expected = [0, 1, 1, 1, 1, 1]
        bad = 0
        for (name, got), want in zip(cases, expected):
            mark = "PASS" if got == want else "FAIL"
            if got != want:
                bad += 1
            print(f"  [{mark}] {name}: exit={got} expected={want}")

        print(f"SELFTEST {'PASS' if bad == 0 else 'FAIL'} cases={len(cases)} mismatched={bad}")
        return 0 if bad == 0 else 1
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


if __name__ == "__main__":
    if "--self-test" in sys.argv:
        sys.exit(self_test())
    sys.exit(run())
