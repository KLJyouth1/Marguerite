#!/usr/bin/env python3
"""离线复跑 sparse_activation 分类器的真实语料评测。

直接读取 core/src/agent/sparse_activation.rs 里的加权关键词表，避免在
Python 里另抄一套分类规则。输入 JSONL 是人工标注集；输出准确率、混淆
矩阵和错分明细。只依赖 Python 标准库，不触发 Rust 编译。
"""
from __future__ import annotations

import argparse
import collections
import json
import re
import sys
from pathlib import Path

if hasattr(sys.stdout, "reconfigure"):
    sys.stdout.reconfigure(encoding="utf-8")

REPO = Path(__file__).resolve().parents[2]
RUST = REPO / "core" / "src" / "agent" / "sparse_activation.rs"
CLASSES = ["Code", "Desktop", "Office", "Data", "Research", "Media", "Ops", "Writing"]


def load_cues() -> dict[str, list[tuple[str, int]]]:
    text = RUST.read_text(encoding="utf-8")
    out: dict[str, list[tuple[str, int]]] = {}
    for name in CLASSES:
        m = re.search(
            rf"const\s+{name.upper()}\s*:\s*&\[\(&str,\s*i32\)\]\s*=\s*&\[(.*?)\];",
            text,
            re.S,
        )
        if not m:
            raise RuntimeError(f"找不到 {name} 加权关键词表：{RUST}")
        out[name] = [
            (word, int(weight))
            for word, weight in re.findall(r'\("((?:[^"\\]|\\.)*?)",\s*(\d+)\)', m.group(1))
        ]
    return out


def classify(text: str, cues: dict[str, list[tuple[str, int]]]) -> str:
    text = text.casefold()
    best_class, best_score = "Chat", 0
    for name in CLASSES:  # 与 Rust 数组同分优先级一致
        score = sum(weight for cue, weight in cues[name] if cue in text)
        if score > best_score:
            best_class, best_score = name, score
    return best_class


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("corpus", type=Path)
    ap.add_argument("--out", type=Path)
    args = ap.parse_args()
    cues = load_cues()
    records = []
    for line in args.corpus.read_text(encoding="utf-8").splitlines():
        if not line.strip():
            continue
        rec = json.loads(line)
        if rec.get("record_type") == "metadata":
            continue
        records.append(rec)

    matrix: dict[str, collections.Counter] = collections.defaultdict(collections.Counter)
    errors = []
    correct = 0
    for rec in records:
        expected = rec["expected"]
        actual = classify(rec["text"], cues)
        matrix[expected][actual] += 1
        if expected == actual:
            correct += 1
        else:
            errors.append(
                {
                    "id": rec["id"],
                    "message_id": rec["message_id"],
                    "expected": expected,
                    "predicted": actual,
                    "text": rec["text"],
                    "rationale": rec["rationale"],
                }
            )

    pairs = sorted(
        (
            {"expected": expected, "predicted": actual, "count": count}
            for expected, row in matrix.items()
            for actual, count in row.items()
            if expected != actual
        ),
        key=lambda item: item["count"],
        reverse=True,
    )
    report = {
        "corpus": str(args.corpus),
        "rust_rules": str(RUST),
        "total": len(records),
        "correct": correct,
        "accuracy": correct / len(records) if records else 0.0,
        "class_counts": {name: matrix[name] for name in sorted(matrix)},
        "confusion_matrix": {name: dict(matrix[name]) for name in sorted(matrix)},
        "most_confused_pairs": pairs[:10],
        "errors": errors,
    }
    if args.out:
        args.out.parent.mkdir(parents=True, exist_ok=True)
        args.out.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"corpus={args.corpus}")
    print(f"accuracy={correct}/{len(records)} = {report['accuracy'] * 100:.1f}%")
    print("most_confused_pairs=")
    for pair in pairs[:5]:
        print(f"  {pair['expected']} -> {pair['predicted']}: {pair['count']}")
    print(f"errors={len(errors)}")
    for err in errors[:20]:
        print(
            f"  #{err['id']} expected={err['expected']} predicted={err['predicted']} "
            f"text={err['text'][:100]}"
        )
    if args.out:
        print(f"report={args.out}")
    return 0 if correct == len(records) else 1


if __name__ == "__main__":
    raise SystemExit(main())
