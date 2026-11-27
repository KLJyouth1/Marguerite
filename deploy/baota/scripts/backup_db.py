#!/usr/bin/env python3
"""用 SQLite backup API 生成一致性快照；路径由调用方以相对路径传入，避免 Git Bash 路径混用。"""
from __future__ import annotations

from pathlib import Path
import sqlite3
import sys

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from app.db import sqlite_path  # noqa: E402
from app.envfile import read_env  # noqa: E402


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: backup_db.py <relative-dest>", file=sys.stderr)
        return 2
    dest = (ROOT / sys.argv[1]).resolve()
    dest.parent.mkdir(parents=True, exist_ok=True)
    source = sqlite_path(read_env().get("DATABASE_URL", "sqlite:///data/site.db"))
    src = sqlite3.connect(source)
    dst = sqlite3.connect(dest)
    try:
        src.backup(dst)
    finally:
        dst.close()
        src.close()
    print(f"db_snapshot={dest.name} bytes={dest.stat().st_size}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
