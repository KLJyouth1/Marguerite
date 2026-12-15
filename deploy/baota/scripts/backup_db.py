#!/usr/bin/env python3
"""生成数据库一致性快照；路径由调用方以相对路径传入，避免 Git Bash 路径混用。

方言由 .env 的 DATABASE_URL 决定：
- sqlite:///...  走 SQLite 官方 backup API（产物是库文件）
- mysql://...     走 mysqldump --single-transaction（产物是 SQL 文本）

MySQL 分支的凭据只写进 0600 的临时 defaults-extra-file，绝不出现在命令行参数里
（命令行对同机所有进程可见）。mysqldump 缺失或执行失败都以非零码退出并说明
原因 —— 静默产出空文件等于没有备份。
"""
from __future__ import annotations

import os
import shutil
import sqlite3
import subprocess
import sys
import tempfile
from pathlib import Path
from urllib.parse import unquote, urlparse

ROOT = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(ROOT))

from app.db import sqlite_path  # noqa: E402
from app.envfile import read_env  # noqa: E402


def _dump_mysql(url: str, dest: Path) -> None:
    if shutil.which("mysqldump") is None:
        raise SystemExit("mysqldump 不可用：MySQL 备份需要 mysql-client（apt install mysql-client / yum install mysql）")
    parsed = urlparse(url)
    database = parsed.path.lstrip("/")
    if not database:
        raise SystemExit("DATABASE_URL 缺少库名：mysql://user:pass@host:port/dbname")
    handle, cnf_name = tempfile.mkstemp(prefix="marguerite-mysqldump-", suffix=".cnf")
    cnf = Path(cnf_name)
    try:
        with os.fdopen(handle, "w", encoding="utf-8") as fh:
            fh.write("[client]\n")
            fh.write("host=%s\n" % (parsed.hostname or "127.0.0.1"))
            fh.write("port=%s\n" % (parsed.port or 3306))
            if parsed.username:
                fh.write("user=%s\n" % unquote(parsed.username))
            if parsed.password:
                fh.write("password=%s\n" % unquote(parsed.password))
            fh.write("default-character-set=utf8mb4\n")
        os.chmod(cnf, 0o600)
        with dest.open("wb") as out:
            proc = subprocess.run(
                [
                    "mysqldump",
                    "--defaults-extra-file=%s" % cnf,
                    "--single-transaction",
                    "--routines",
                    "--triggers",
                    "--set-gtid-purged=OFF",
                    "--no-tablespaces",
                    database,
                ],
                stdout=out,
                stderr=subprocess.PIPE,
            )
        if proc.returncode != 0:
            dest.unlink(missing_ok=True)
            raise SystemExit("mysqldump 失败: " + proc.stderr.decode("utf-8", "replace")[:300])
    finally:
        cnf.unlink(missing_ok=True)


def main() -> int:
    if len(sys.argv) != 2:
        print("usage: backup_db.py <relative-dest>", file=sys.stderr)
        return 2
    dest = (ROOT / sys.argv[1]).resolve()
    dest.parent.mkdir(parents=True, exist_ok=True)
    url = read_env().get("DATABASE_URL", "sqlite:///data/site.db")
    if url.startswith("mysql"):
        _dump_mysql(url, dest)
        print(f"db_snapshot={dest.name} bytes={dest.stat().st_size} dialect=mysql")
        return 0
    source = sqlite_path(url)
    src = sqlite3.connect(source)
    dst = sqlite3.connect(dest)
    try:
        src.backup(dst)
    finally:
        dst.close()
        src.close()
    print(f"db_snapshot={dest.name} bytes={dest.stat().st_size} dialect=sqlite")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
