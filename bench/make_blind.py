#!/usr/bin/env python3
"""Package de-identified paired artifacts for independent blind review."""
from __future__ import annotations

import argparse
import fnmatch
import hashlib
import json
from pathlib import Path
import random
import re
import shutil

BENCH = Path(__file__).resolve().parent
TEXT_SUFFIXES = {".py", ".md", ".json", ".csv", ".txt", ".yaml", ".yml", ".toml", ".ini"}
IDENTITY = re.compile(r"marguerite|deepseek\s+harness|\bdsh\b", re.I)


def read_json(path: Path):
    return json.loads(path.read_text(encoding="utf-8"))


def write_json(path: Path, value) -> None:
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(value, ensure_ascii=False, indent=2), encoding="utf-8")


def digest(path: Path) -> str:
    return hashlib.sha256(path.read_bytes()).hexdigest()


def scrub_text(text: str) -> str:
    text = IDENTITY.sub("harness", text)
    text = re.sub(r"[A-Za-z]:[\\/][^\s`'\"]+", "<path>", text)
    return text


def copy_artifact(source: Path, target: Path) -> None:
    target.parent.mkdir(parents=True, exist_ok=True)
    if source.suffix.lower() in TEXT_SUFFIXES:
        text = source.read_text(encoding="utf-8", errors="replace")
        target.write_text(scrub_text(text), encoding="utf-8")
    else:
        shutil.copy2(source, target)


def artifacts(task: dict, workspace: Path) -> list[Path]:
    manifest_path = workspace / "fixture_manifest.json"
    originals = set(read_json(manifest_path)) if manifest_path.is_file() else set()
    excluded = {"behavior.json", "fixture_manifest.json", "actual_cli.json", "invalid.json", "empty.csv", "bad.csv"}
    found = []
    for path in workspace.rglob("*"):
        if not path.is_file():
            continue
        relative = path.relative_to(workspace).as_posix()
        if relative in originals or path.name in excluded:
            continue
        if "__pycache__" in path.parts or ".pytest_cache" in path.parts or path.name.endswith(".out"):
            continue
        found.append(path)
    return sorted(found)


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("run_id")
    parser.add_argument("--seed", type=int, default=20261103)
    args = parser.parse_args()
    run_root = BENCH / "runs" / args.run_id
    blind_root = run_root / "blind"
    review_root = blind_root / "review-packets"
    review_root.mkdir(parents=True, exist_ok=True)
    rng = random.Random(args.seed)
    mapping = {"run_id": args.run_id, "seed": args.seed, "tasks": {}}
    for task_path in sorted((BENCH / "tasks").glob("*.json")):
        task = read_json(task_path)
        sides = ["dsh", "marguerite"]
        rng.shuffle(sides)
        labels = [f"{task['id']}-X", f"{task['id']}-Y"]
        task_map = {}
        for side, label in zip(sides, labels):
            task_root = run_root / side / task["id"]
            workspace = task_root / "workspace"
            packet = review_root / task["id"] / label
            packet.mkdir(parents=True, exist_ok=True)
            copied = []
            for source in artifacts(task, workspace):
                relative = source.relative_to(workspace)
                target = packet / relative
                copy_artifact(source, target)
                copied.append({"path": str(relative), "sha256_before_identity_scrub": digest(source), "sha256_review_copy": digest(target)})
            result = read_json(task_root / "result.json") if (task_root / "result.json").is_file() else {}
            phases = result.get("phases", [])
            if phases:
                response_path = Path(phases[-1]["stdout"])
                if response_path.is_file():
                    copy_artifact(response_path, packet / "response.txt")
            write_json(packet / "task.json", {"id": task["id"], "category": task["category"], "prompt": task.get("prompt") or task.get("phases"), "success_criteria": task["success_criteria"]})
            task_map[label] = {"side": side, "source": str(task_root), "files": copied}
        mapping["tasks"][task["id"]] = task_map
    write_json(blind_root / "blind-mapping.json", mapping)
    print(f"REVIEW_ROOT={review_root}")
    print(f"PRIVATE_MAPPING={blind_root / 'blind-mapping.json'}")


if __name__ == "__main__":
    main()
