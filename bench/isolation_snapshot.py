#!/usr/bin/env python3
"""Hash protected user-state files without exposing their contents."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    home = Path.home()
    local = Path(os.environ.get("LOCALAPPDATA", home / "AppData" / "Local"))
    paths = [
        home / ".marguerite" / "config.yaml",
        home / ".marguerite" / "models.json",
        home / ".marguerite" / ".env",
        home / ".marguerite" / "sessions.db",
        home / ".marguerite" / "usage.db",
        home / ".dsh" / "settings.yaml",
        home / ".dsh" / ".credentials.yaml",
        local / "Marguerite" / ".marguerite" / "progress.md",
        local / "Marguerite" / ".marguerite" / "project-memory.md",
    ]
    snapshot = {}
    for path in paths:
        if not path.is_file():
            snapshot[str(path)] = {"exists": False}
            continue
        stat = path.stat()
        snapshot[str(path)] = {"exists": True, "size": stat.st_size, "mtime_ns": stat.st_mtime_ns, "sha256": hashlib.sha256(path.read_bytes()).hexdigest()}
    args.output.parent.mkdir(parents=True, exist_ok=True)
    args.output.write_text(json.dumps(snapshot, ensure_ascii=False, indent=2), encoding="utf-8")
    print(f"ISOLATION_SNAPSHOT={args.output}")


if __name__ == "__main__":
    main()
