#!/usr/bin/env python3
"""KB evidence retrieval smoke benchmark (fixture-based, reproducible).

NOT MultiHop-RAG / FRAMES and must not be presented as a public benchmark.
Measures a narrow contract: unique evidence tokens are top1 retrievable and the
returned citation exactly matches the indexed doc/chunk. Real results are produced
by `core/src/bin/kb_evidence_eval.rs` through the actual Rust KnowledgeBase.
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import subprocess
import sys
import tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parents[1]
DEFAULT_FIXTURE = ROOT / "artifacts" / "kb-eval" / "evidence-fixture.jsonl"
EVAL_MARKER = "KB_EVAL_JSON:"


def load_fixture(path: Path) -> list[dict]:
    rows = []
    for line_no, line in enumerate(path.read_text(encoding="utf-8-sig").splitlines(), 1):
        if not line.strip():
            continue
        row = json.loads(line)
        required = {"case_id", "query_token", "doc_id", "chunk_index"}
        missing = required - row.keys()
        if missing:
            raise ValueError(f"fixture line {line_no} missing {sorted(missing)}")
        if not isinstance(row["chunk_index"], int):
            raise ValueError(f"fixture line {line_no}: chunk_index must be int")
        rows.append(row)
    if not rows:
        raise ValueError("fixture is empty")
    case_ids = [row["case_id"] for row in rows]
    if len(case_ids) != len(set(case_ids)):
        raise ValueError("duplicate case_id")
    return rows


def score_results(fixture: list[dict], exported: dict, fixture_path: Path = DEFAULT_FIXTURE) -> dict:
    cases = exported.get("cases")
    if not isinstance(cases, dict):
        raise ValueError("results must contain an object named cases")
    total = len(fixture)
    hit = 0
    citation_exact = 0
    wrong_doc = 0
    missing = 0
    details = []
    for row in fixture:
        case = cases.get(row["case_id"])
        if not isinstance(case, dict):
            missing += 1
            details.append({"case_id": row["case_id"], "verdict": "missing_export"})
            continue
        items = case.get("items") or []
        top = items[0] if items else {}
        chunk_index = top.get("chunk_index")
        if isinstance(chunk_index, str) and chunk_index.isdigit():
            chunk_index = int(chunk_index)
        chunk_ok = top.get("doc_id") == row["doc_id"] and chunk_index == row["chunk_index"]
        hit += int(chunk_ok)
        citation = top.get("citation", "")
        expected = f"kb://{row['doc_id']}/chunk/{row['chunk_index']}"
        citation_ok = citation == expected
        citation_exact += int(citation_ok)
        if top.get("doc_id") not in (None, row["doc_id"]):
            wrong_doc += 1
        details.append({
            "case_id": row["case_id"],
            "verdict": "pass" if chunk_ok and citation_ok else "fail",
            "expected": expected,
            "actual": citation,
        })
    return {
        "kind": "synthetic_evidence_top1",
        "public_benchmark": False,
        "total": total,
        "top1_chunk_hit": round(hit / total, 6),
        "exact_citation_rate": round(citation_exact / total, 6),
        "wrong_doc_top1": wrong_doc,
        "missing_exports": missing,
        "fixture_sha256": hashlib.sha256(fixture_path.read_bytes()).hexdigest(),
        "details": details,
        "boundary": "只覆盖唯一 token 的 top1 证据定位与 citation 形状；不代表多跳推理、语义概括、引用蕴含或公开 benchmark 成绩",
    }


def extract_json(stdout: str) -> dict:
    for line in reversed(stdout.splitlines()):
        if EVAL_MARKER in line:
            return json.loads(line.split(EVAL_MARKER, 1)[1].strip())
    raise ValueError(f"Rust runner did not emit {EVAL_MARKER}; refusing to score empty output")


def run_rust(fixture: Path) -> dict:
    # The Rust runner includes the default fixture at compile time. A custom fixture
    # would silently score different data, so fail loudly instead of ignoring it.
    if fixture.resolve() != DEFAULT_FIXTURE.resolve():
        raise ValueError("--run only supports the compiled-in default fixture; use --results for custom exports")
    env = os.environ.copy()
    # 禁止评测把构建产物指向 E 盘；未显式设置时使用仓库内临时 target。
    env.setdefault("CARGO_TARGET_DIR", str(ROOT.parent / "temp" / "target-kb-eval"))
    command = ["cargo", "run", "-p", "marguerite-core", "--bin", "kb_evidence_eval", "--quiet"]
    completed = subprocess.run(command, cwd=ROOT, env=env, text=True,
                               encoding="utf-8", errors="replace", capture_output=True)
    if completed.returncode != 0:
        sys.stderr.write(completed.stdout[-4000:] + "\n" + completed.stderr[-4000:])
        raise RuntimeError(f"Rust evidence runner exited {completed.returncode}")
    return extract_json(completed.stdout)


def self_test() -> int:
    fixture = [{"case_id": "c1", "doc_id": "doc_0", "chunk_index": 1}]
    good = {"cases": {"c1": {"items": [{"doc_id": "doc_0", "chunk_index": 1,
                                        "citation": "kb://doc_0/chunk/1"}]}}}
    bad = {"cases": {"c1": {"items": [{"doc_id": "doc_9", "chunk_index": 0,
                                       "citation": "kb://doc_9/chunk/0"}]}}}
    assert score_results(fixture, good)["top1_chunk_hit"] == 1.0
    failed = score_results(fixture, bad)
    assert failed["top1_chunk_hit"] == 0.0 and failed["exact_citation_rate"] == 0.0
    try:
        extract_json("cargo noise\n")
    except ValueError:
        pass
    else:
        raise AssertionError("missing marker must not produce a score")
    print("EVAL_SELF_TEST_OK good=pass bad=fail missing_marker=rejected")
    return 0


def main() -> int:
    if hasattr(sys.stdout, "reconfigure"):
        sys.stdout.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser()
    parser.add_argument("--fixture", type=Path, default=DEFAULT_FIXTURE)
    parser.add_argument("--results", type=Path, help="existing exported results; skips Rust runner")
    parser.add_argument("--run", action="store_true", help="run the real Rust KB and score its output")
    parser.add_argument("--self-test", action="store_true")
    parser.add_argument("--output", type=Path)
    args = parser.parse_args()
    if args.self_test:
        return self_test()
    fixture = load_fixture(args.fixture)
    if args.results:
        exported = json.loads(args.results.read_text(encoding="utf-8-sig"))
    elif args.run:
        exported = run_rust(args.fixture)
    else:
        print(f"FIXTURE_OK cases={len(fixture)}")
        print("NOT_RUN: use --run or --results; no score fabricated")
        return 2
    report = score_results(fixture, exported, args.fixture)
    text = json.dumps(report, ensure_ascii=False, indent=2) + "\n"
    if args.output:
        args.output.parent.mkdir(parents=True, exist_ok=True)
        args.output.write_text(text, encoding="utf-8")
    print(json.dumps({k: v for k, v in report.items() if k != "details"}, ensure_ascii=False, indent=2))
    return 0 if (report["top1_chunk_hit"] == 1.0
                 and report["exact_citation_rate"] == 1.0
                 and report["missing_exports"] == 0) else 1


if __name__ == "__main__":
    raise SystemExit(main())
