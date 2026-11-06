#!/usr/bin/env python3
"""离线复算技能 relevance 与 top-k，和 sparse_activation 同公式同数据。

真实数据：本机 258 个技能目录快照（96 字描述截断、BOM 处理）。
真实规则：tokenize / relevance_score / MIN_RELEVANCE=0.12 / core skill 判定。
用途：当 Rust 编译被其他线阻断时，仍能得到可核对的技能决策表。
"""
from __future__ import annotations

import collections
import json
import math
import os
import re
from pathlib import Path

import yaml

from eval_sparse_classifier import classify

ROOT = Path(os.environ["LOCALAPPDATA"]) / "Marguerite" / "skills"
TASK = "修复 Rust 编译错误并补回归测试"
MIN_RELEVANCE = 0.12
TOP_K = 10


def tokenize(text: str) -> set[str]:
    out: set[str] = set()
    ascii_run: list[str] = []
    cjk_run: list[str] = []

    def flush_ascii() -> None:
        nonlocal ascii_run
        if len(ascii_run) >= 2:
            out.add("".join(ascii_run))
        ascii_run = []

    def flush_cjk() -> None:
        nonlocal cjk_run
        if len(cjk_run) >= 2:
            for a, b in zip(cjk_run, cjk_run[1:]):
                out.add(a + b)
        elif len(cjk_run) == 1:
            out.add(cjk_run[0])
        cjk_run = []

    for ch in text.lower():
        if ch.isascii() and ch.isalnum():
            flush_cjk()
            ascii_run.append(ch)
        elif is_cjk(ch):
            flush_ascii()
            cjk_run.append(ch)
        else:
            flush_ascii()
            flush_cjk()
    flush_ascii()
    flush_cjk()
    return out


def is_cjk(ch: str) -> bool:
    n = ord(ch)
    return (
        0x3400 <= n <= 0x4DBF
        or 0x4E00 <= n <= 0x9FFF
        or 0x3040 <= n <= 0x30FF
        or 0xAC00 <= n <= 0xD7AF
    )


def tag_matches(tag: str, token: str) -> bool:
    if tag == token:
        return True
    if len(tag) < 3 or len(token) < 3:
        return False
    return tag in token or token in tag


def is_core_skill(name: str, description: str) -> bool:
    name = name.lower()
    desc = description.lower()
    name_cues = ["security", "safety", "guard", "approval", "policy", "reliab", "verify", "scanner"]
    name_aux = ["audit", "check", "scan", "review"]
    desc_cues = ["安全", "审批", "可靠性", "合规", "护栏"]
    name_signal = any(cue in name for cue in name_cues)
    desc_signal = any(cue in desc for cue in desc_cues) and any(cue in name for cue in name_aux)
    return name_signal or desc_signal


def relevance(task_text: str, name: str, description: str, task_class: str) -> tuple[float, list[str]]:
    query = tokenize(task_text)
    if not query:
        return 0.0, []
    candidate_tokens = tokenize(f"{name} {description}")
    tags = tokenize(name) | tokenize(description)
    matched = sorted(
        token
        for token in query
        if token in candidate_tokens or any(tag_matches(tag, token) for tag in tags)
    )
    score = len(matched) / len(query)
    if name and name.lower() in task_text.lower():
        score += 0.25
    if task_class in tags:
        score += 0.15
    return min(score, 1.0), matched


def load_skills() -> list[tuple[str, str]]:
    candidates = []
    for dirpath, _, filenames in os.walk(ROOT):
        for filename in filenames:
            path = Path(dirpath) / filename
            if filename == "SKILL.md" or (Path(dirpath) == ROOT and filename.lower().endswith((".yaml", ".yml"))):
                candidates.append(path)
    candidates.sort(key=lambda p: str(p))
    seen = set()
    out = []
    for path in candidates:
        try:
            text = path.read_text(encoding="utf-8-sig", errors="ignore")
            if path.name == "SKILL.md":
                if not text.startswith("---"):
                    continue
                end = text.find("\n---", 3)
                if end < 0:
                    continue
                front = text[3:end]
                body = text[end:]
                if not body.strip():
                    continue
            else:
                front = text
            data = yaml.safe_load(front) or {}
            name = str(data.get("name", "")).strip()
            if not name or name in seen:
                continue
            desc = str(data.get("description", "")).strip()[:96]
            seen.add(name)
            out.append((name, desc))
        except Exception:
            continue
    out.sort(key=lambda item: item[0])
    return out


def main() -> None:
    skills = load_skills()
    task_class = classify(TASK, __import__("eval_sparse_classifier").load_cues()).lower()
    rows = []
    for name, desc in skills:
        rel, matched = relevance(TASK, name, desc, task_class)
        core = is_core_skill(name, desc)
        # 本次复算采用全新统计：calls=0、hit=0.5、selections=0、total_selections=0。
        score = 3.0 * rel + 0.5 * 0.0 + 0.8 * 0.5 + 0.6 * math.sqrt(math.log(2.0))
        rows.append(
            {
                "id": f"skill:{name}",
                "relevance": rel,
                "score": score,
                "always_on": core,
                "matched": matched,
            }
        )
    optional = sorted(
        (row for row in rows if not row["always_on"]),
        key=lambda row: (-row["score"], row["id"]),
    )
    taken = 0
    for row in optional:
        if row["relevance"] < MIN_RELEVANCE:
            row["selected"] = False
            row["reason"] = "low_relevance"
        elif taken < TOP_K:
            row["selected"] = True
            row["reason"] = "top_k"
            taken += 1
        else:
            row["selected"] = False
            row["reason"] = "top_k_cut"
    for row in rows:
        if row["always_on"]:
            row["selected"] = True
            row["reason"] = "always_on"
    ranked = sorted(rows, key=lambda row: (-row["score"], row["id"]))
    for index, row in enumerate(ranked, 1):
        row["rank"] = index
    selected = [row["id"] for row in ranked if row["selected"]]
    near = [
        row
        for row in ranked
        if not row["selected"] and 0.08 <= row["relevance"] <= MIN_RELEVANCE
    ]
    report = {
        "task": TASK,
        "task_class": task_class,
        "candidate_count": len(rows),
        "selected_count": len(selected),
        "selected_optional_count": taken,
        "top_k_skills": TOP_K,
        "threshold": MIN_RELEVANCE,
        "items": ranked,
        "near_threshold_if_relaxed_to_0_08": near,
        "note": "relevance/score 按 sparse_activation 同公式离线复算；全新统计 calls=0/hit=0.5/selections=0。",
    }
    path = Path("docs/audit/skill-candidates-rust-fix-2026-11-03.json")
    path.write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"skills={len(rows)} selected={len(selected)} optional={taken}")
    print("selected=", selected)
    print(f"report={path}")


if __name__ == "__main__":
    main()
