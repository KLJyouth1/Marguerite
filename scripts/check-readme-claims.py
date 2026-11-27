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
numbers, the set of gated scripts, the heading shape, the gate total, the
dispatch count, and the capability self-audit counts.

The dispatch count ("--all dispatches N checks") is the one figure whose truth
source is neither a test run nor a document: it is recomputed from verify.sh's
`--all` block on every run. It is checked in three documents (both READMEs and
AGENTS.md) and, because the claim is "N checks on date D", it needs a dated line
stating the same count in docs/agents/02-build-and-test.md -- not an exit-0 run,
which would mean something stronger than the sentence claims.

Exit codes
----------
0  both READMEs agree, every N/N gate claim has a same-date exit-0 record in
   docs/agents/02-build-and-test.md, every dispatch-count claim matches verify.sh
   and carries a recorded measurement date, and the self-audit counts match the
   registry
1  a discrepancy (each is printed)
2  could not verify (a README, AGENTS.md or evidence file missing, a pattern
   matched nothing, verify.sh unreadable, or the registry unparseable) -- never a pass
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
# The dispatch-count claim ("--all dispatches N checks" / "整道闸门调度 N 项检查" /
# AGENTS' table cell). One exact pattern per document: a loose pattern could match
# a different number on the same page and stay green while the real claim rotted.
GATE_COUNT_CLAIMS = {
    "README.md": re.compile(r"full gate dispatches \*\*(\d+) checks\*\*"),
    "README.zh-Hans.md": re.compile(r"整道闸门调度 \*\*(\d+) 项\*\*检查"),
    "AGENTS.md": re.compile(r"\| `--all`（默认） .*?= \*\*(\d+) 项检查\*\*"),
}
HEADING = re.compile(r"^(#{2,3})\s+(\S+)", re.M)
EMOJI = re.compile("[\U0001F300-\U0001FAFF\u2600-\u27BF]")
GATED_SCRIPT = re.compile(r"`(scripts/[\w.\-]+)`")
# Facts a README may legitimately omit in **both** languages. Today that is only
# the N/N gate claim: declining to claim "all green" is honest, and the gate
# below still rejects an N/N that no dated exit-0 record backs.
OPTIONAL_FACTS = {"gate_total"}
# A dispatched check inside the `--all` block, e.g. `  check_core_tests`.
DISPATCH = re.compile(
    r'^\s{2}(?:(check_\w+)\s*$|run_precheck\s+(check_\w+)\s*$|run_dependent\s+"[^"]+"\s+(check_\w+)\s*$)'
)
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
            calls.append(next(group for group in m.groups() if group))
    return calls


def gate_count_claim(name: str, text: str) -> tuple[int, str | None, int] | None:
    """(documented dispatch count, same-line measurement date, line), or None.

    `None` means the document does not carry exactly one count claim: silence or
    ambiguity is not a fact this axis can police, so the caller reports it.
    """
    matches = list(GATE_COUNT_CLAIMS[name].finditer(text))
    if len(matches) != 1:
        return None
    match = matches[0]
    line_start = text.rfind("\n", 0, match.start()) + 1
    line_end = text.find("\n", match.end())
    if line_end < 0:
        line_end = len(text)
    # First date *after* the number, not the last date on the line: AGENTS' row
    # carries historical "较 2026-11-07 的 47 项" notes further right.
    dates = MEASUREMENT_DATE.findall(text[match.end():line_end])
    return int(match.group(1)), (dates[0] if dates else None), text.count("\n", 0, match.start()) + 1


def count_record_dates(evidence_text: str, count: int) -> set[str]:
    """Dates of evidence lines that state this dispatch count (e.g. `49 项`)."""
    pattern = re.compile(rf"(?<![\d]){count}(?![\d])\s*(?:项|checks)", re.IGNORECASE)
    dates: set[str] = set()
    for line in evidence_text.splitlines():
        if pattern.search(line):
            dates.update(MEASUREMENT_DATE.findall(line))
    return dates


def gate_count_violations(
    name: str, text: str, actual_count: int, evidence_text: str
) -> list[str]:
    """Reject a dispatch-count claim that is unstated, stale, undated or unrecorded.

    Unlike an N/N claim, a count claim is not an all-green claim: the READMEs
    explicitly decline to assert that all N checks pass. What it does assert is
    "on date D the gate dispatched N checks", so the record it needs is a dated
    line stating the same count — not an exit-0 run.
    """
    found = gate_count_claim(name, text)
    if found is None:
        return [f"{name}: 调度项数声明的匹配数不是 1（/{GATE_COUNT_CLAIMS[name].pattern}/）"]
    documented, date, line = found
    if documented != actual_count:
        return [f"{name}:{line}: 声称 {documented} 项，verify.sh --all 实际调度 {actual_count} 项"]
    if not date:
        return [f"{name}:{line}: 项数声明缺同日测期"]
    recorded = count_record_dates(evidence_text, documented)
    if not recorded:
        return [
            f"{name}:{line}: 测期 {date} 无依据：{GATE_EVIDENCE.relative_to(REPO_ROOT)} 里"
            f"没有『{documented} 项』的带日期记录"
        ]
    if date not in recorded:
        return [f"{name}:{line}: 测期 {date} 与记录日期 {sorted(recorded)} 不一致"]
    return []


def gate_claim_violations(
    text: str, evidence_text: str, actual_count: int | None = None
) -> list[str]:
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
        if actual_count is not None and int(total) != actual_count:
            violations.append(
                f"claims {claim}, but verify.sh --all actually dispatches {actual_count} checks"
            )
            continue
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


def optional_fact_gaps(left: dict, right: dict) -> list[str]:
    """Optional facts that one README states and the other omits.

    A README may decline to make the N/N gate claim, but the two languages
    must not disagree about whether the claim exists.
    """
    return [
        key
        for key in sorted(OPTIONAL_FACTS)
        if bool(left.get(key)) != bool(right.get(key))
    ]


# ---------------------------------------------------------------- 规则条数轴
# 为什么单列一条：全仓「调度项数」有门禁（`dispatched_checks()` 从 verify.sh 静态重算，
# 三份文档对着它核），「开工契约有几条」却没有 —— 于是 AGENTS.md 写「（20 条）」而本册
# 已经 26 条，漂了很久没人发现。真值只有一个：本册 §B 的 `### R<n>` 小标题个数；
# 其它文档的声明只被对照，不当真值。
RULE_BOOK = REPO_ROOT / "docs" / "agents" / "08-kickoff-contract.md"
RULE_DECL_SITES: dict[str, list[str]] = {
    "AGENTS.md": [r"开工契约（(\d+) 条）"],
    "docs/agents/08-kickoff-contract.md": [
        r"只放 (\d+) 条核心规则",
        r"开工契约（(\d+) 条可判定规则）",
        r"只留 (\d+) 条，每条都是可判定的",
        r"## B\. (\d+) 条规则",
    ],
    "docs/agents/skills/marguerite-kickoff-contract/SKILL.md": [
        r"：(\d+) 条可判定规则",
        r"# Marguerite 开工契约（(\d+) 条）",
        r"## (\d+) 条（一行版）",
    ],
}


def rule_count_truth(text: str) -> tuple[int, list[int]]:
    """规则真值 = 本册 `### R<n>` 标题个数。同时返回编号序列供连续性检查。"""
    numbers = [int(m) for m in re.findall(r"(?m)^### R(\d+)", text)]
    return len(numbers), numbers


def rule_count_violations(
    actual: int, numbers: list[int], texts: dict[str, str | None]
) -> list[str]:
    """每个声明点必须存在、且等于真值。

    声明点消失也判红：正则不再匹配时静默视为一致，正是本仓定义的「假门禁」。
    """
    if not numbers:
        return ["08-kickoff-contract.md 里数不出任何 `### R<n>` 标题 —— 真值为 0 不能算通过"]
    errors: list[str] = []
    if sorted(numbers) != list(range(1, actual + 1)):
        errors.append(f"规则编号不连续（数出 {actual} 条）: {numbers}")
    for name, patterns in RULE_DECL_SITES.items():
        text = texts.get(name)
        if text is None:
            errors.append(f"{name}: 读不到，无法对账")
            continue
        for pattern in patterns:
            found = [int(value) for value in re.findall(pattern, text)]
            if not found:
                errors.append(f"{name}: 声明点消失（/{pattern}/ 不再匹配），不得静默当作一致")
            for value in found:
                if value != actual:
                    errors.append(f"{name}: 声明 {value} 条，但本册实际 {actual} 条")
    return errors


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
        "dispatch count mismatch is rejected": len(gate_claim_violations(
            "measured **28/28** on 2026-11-01", evidence, actual_count=29)) == 1,
        "matching dispatch count is accepted": gate_claim_violations(
            "measured **28/28** on 2026-11-01", evidence, actual_count=28) == [],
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
        "both READMEs may omit the N/N claim": optional_fact_gaps(
            {"gate_total": []}, {"gate_total": []}) == [],
        "one README claiming N/N while the other omits it is a gap": optional_fact_gaps(
            {"gate_total": []}, {"gate_total": ["28/28"]}) == ["gate_total"],
        "both READMEs claiming the same N/N is no gap": optional_fact_gaps(
            {"gate_total": ["28/28"]}, {"gate_total": ["28/28"]}) == [],
        "dispatch count without a record is rejected": len(gate_count_violations(
            "README.md", "the full gate dispatches **49 checks**, measured on 2026-11-09 by x",
            49, "2026-11-06 当前完整调度为 43 项")) == 1,
        "dispatch count with a same-date record is accepted": gate_count_violations(
            "README.md", "the full gate dispatches **49 checks**, measured on 2026-11-09 by x",
            49, "2026-11-09 静态重算 `verify.sh` 的 `--all` 块得 49 项") == [],
        "stale dispatch count is rejected": len(gate_count_violations(
            "README.md", "the full gate dispatches **49 checks**, measured on 2026-11-09 by x",
            50, "2026-11-09 静态重算 49 项")) == 1,
        "undated dispatch count is rejected": len(gate_count_violations(
            "README.md", "the full gate dispatches **49 checks**", 49, "2026-11-09 静态重算 49 项")) == 1,
        "wrong dispatch date is rejected": len(gate_count_violations(
            "README.md", "the full gate dispatches **49 checks**, measured on 2026-11-10 by x",
            49, "2026-11-09 静态重算 49 项")) == 1,
        "AGENTS table cell is recognised": gate_count_claim(
            "AGENTS.md", "| `--all`（默认） | 三层 = **49 项检查**（2026-11-09 实测）"
        ) == (49, "2026-11-09", 1),
        "rule count drift is rejected": any(
            "声明 20 条" in item
            for item in rule_count_violations(27, list(range(1, 28)), {
                "AGENTS.md": "开工契约（20 条）",
                "docs/agents/08-kickoff-contract.md": (
                    "只放 27 条核心规则 开工契约（27 条可判定规则） "
                    "只留 27 条，每条都是可判定的 ## B. 27 条规则"
                ),
                "docs/agents/skills/marguerite-kickoff-contract/SKILL.md": (
                    "：27 条可判定规则 # Marguerite 开工契约（27 条） ## 27 条（一行版）"
                ),
            })
        ),
        "vanished rule declaration site is rejected": any(
            "声明点消失" in item
            for item in rule_count_violations(27, list(range(1, 28)), {
                "AGENTS.md": "开工契约（27 条）",
                "docs/agents/08-kickoff-contract.md": (
                    "只放 27 条核心规则 开工契约（27 条可判定规则） 只留 27 条，每条都是可判定的"
                ),
                "docs/agents/skills/marguerite-kickoff-contract/SKILL.md": (
                    "：27 条可判定规则 # Marguerite 开工契约（27 条） ## 27 条（一行版）"
                ),
            })
        ),
        "zero rule headings is rejected": rule_count_violations(
            0, [], {"AGENTS.md": "开工契约（0 条）"}) != [],
        "consistent rule declarations pass": rule_count_violations(1, [1], {
            "AGENTS.md": "开工契约（1 条）",
            "docs/agents/08-kickoff-contract.md": (
                "只放 1 条核心规则 开工契约（1 条可判定规则） 只留 1 条，每条都是可判定的 ## B. 1 条规则"
            ),
            "docs/agents/skills/marguerite-kickoff-contract/SKILL.md": (
                "：1 条可判定规则 # Marguerite 开工契约（1 条） ## 1 条（一行版）"
            ),
        }) == [],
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
        print("SCANNED=0")
        return 2

    per = {name: facts(p) for name, p in READMES.items()}
    scanned = len(per)
    print(f"SCANNED={scanned}")
    if scanned == 0:
        print("[FAIL] 扫描面为 0：没有可比对的 README", file=sys.stderr)
        return 1
    names = list(READMES)
    left, right = per[names[0]], per[names[1]]
    bad = 0

    # Honesty guard: a pattern that silently stops matching would make this check
    # vacuous (the failure mode this repository calls a "fake gate").
    #
    # `gate_total` is the one exempt fact. A README is allowed to make **no** N/N
    # gate claim at all: on 2026-11-06 the dispatch count moved to 43 without a
    # clean run of the current matrix, so "43/43" would be a lie and the old
    # "28/28" was staler than the sentence around it. Absence of a claim is not
    # "cannot measure" — the claim policing below still rejects any N/N that has
    # no dated exit-0 record, and the EN/ZH cross-check still rejects one README
    # claiming N/N while the other stays silent.
    OPTIONAL_FACTS = {"gate_total"}
    empty = [k for k, v in left.items() if not v and k not in OPTIONAL_FACTS]
    if empty:
        print(f"[SKIP] not verified: no data extracted for {empty}", file=sys.stderr)
        return 2
    gaps = optional_fact_gaps(left, right)
    if gaps:
        bad = 1
        print(
            "  MISMATCH optional facts: one README states %s and the other does not"
            % ", ".join(gaps)
        )
    elif not left["gate_total"]:
        print(
            "  note: neither README states an N/N gate claim — there is no "
            "all-green claim to police (an N/N without a dated exit-0 record "
            "would still fail)"
        )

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
        violations = gate_claim_violations(
            READMES[name].read_text(encoding="utf-8"), evidence_text, actual_count=len(calls)
        )
        for violation in violations:
            bad = 1
            print(f"  MISMATCH unsupported gate claim in {name}: {violation}")
            print(f"    required record: {GATE_EVIDENCE.relative_to(REPO_ROOT)} (same date, N/N, exit 0)")

    # Dispatch-count axis: a static fact about verify.sh, so it must not ride on
    # test logs (2026-11-09 moved here from check-test-baselines.py, which skipped
    # the whole script when no --core-log/--webui-log was supplied). Docs are only
    # the object under check; the number is always recomputed from verify.sh.
    gate_docs = {**READMES, "AGENTS.md": REPO_ROOT / "AGENTS.md"}
    gate_dates: dict[str, str] = {}
    gate_scanned = 0
    for name, path in gate_docs.items():
        try:
            text = path.read_text(encoding="utf-8")
        except OSError as exc:
            print(f"[SKIP] not verified: cannot read {name}: {exc}", file=sys.stderr)
            return 2
        gate_scanned += 1
        found = gate_count_claim(name, text)
        if found and found[1]:
            gate_dates[name] = found[1]
        for violation in gate_count_violations(name, text, len(calls), evidence_text):
            bad = 1
            print(f"  MISMATCH dispatch-count claim: {violation}")
    print(f"GATE_SCANNED={gate_scanned}")
    if gate_scanned == 0:
        print("[FAIL] 扫描面为 0：没有任何文档参与调度项数对账", file=sys.stderr)
        return 1
    if len(set(gate_dates.values())) > 1:
        bad = 1
        print(f"  MISMATCH 三份文档的调度项数测期不一致：{gate_dates}")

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

    # 规则条数轴：真值只看本册 `### R<n>` 个数，三处声明必须存在且等于真值。
    try:
        book_text = RULE_BOOK.read_text(encoding="utf-8")
    except OSError as exc:
        print(f"[SKIP] not verified: cannot read {RULE_BOOK}: {exc}", file=sys.stderr)
        return 2
    rule_total, rule_numbers = rule_count_truth(book_text)
    decl_texts: dict[str, str | None] = {"docs/agents/08-kickoff-contract.md": book_text}
    for decl_name in RULE_DECL_SITES:
        if decl_name == "docs/agents/08-kickoff-contract.md":
            continue
        decl_path = REPO_ROOT / decl_name
        try:
            decl_texts[decl_name] = decl_path.read_text(encoding="utf-8")
        except OSError:
            decl_texts[decl_name] = None
    for violation in rule_count_violations(rule_total, rule_numbers, decl_texts):
        bad = 1
        print(f"  MISMATCH rule-count claim: {violation}")
    print(f"RULE_BOOK_COUNT={rule_total}")

    if bad:
        print(
            "\n[FAIL] the READMEs disagree with each other, with the measurement record, "
            "or with the capability registry",
            file=sys.stderr,
        )
        return 1
    print(
        f"[PASS] both READMEs agree on every hard fact; "
        f"N/N gate claims have dated exit-0 records; "
        f"verify.sh --all dispatches {len(calls)} checks and all {gate_scanned} documents state it "
        f"with the same dated measurement record; "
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
