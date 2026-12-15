#!/usr/bin/env python3
"""Marguerite 全量容灾备份脚本。

产物目录 /var/lib/marguerite-backups/full-<UTC时间戳>/ 内含：
  db-marguerite.sql.gz   MySQL marguerite 库逻辑备份（mysqldump 单事务一致性）
  site-files.tar.gz      /var/www/marguerite 静态站点（默认不含 downloads 大资产）
  downloads.tar.gz       /var/www/marguerite/downloads（可选，--with-downloads）
  config.tar.gz          /etc/marguerite-site.env /etc/marguerite-mysql.cnf Nginx 站点配置
  gateway-data.tar.gz    /var/lib/marguerite 网关数据
  manifest.json          各产物 SHA256、大小、生成时间与保留策略元数据

退出码：0 成功；1 任一关键产物失败（db/config 为关键，downloads 失败降级为警告）。
"""
from __future__ import annotations

import argparse
import hashlib
import json
import os
import shutil
import subprocess
import sys
import tarfile
import time
from datetime import datetime, timezone
from pathlib import Path

BACKUP_ROOT = Path("/var/lib/marguerite-backups")
MYSQL_CNF = Path("/etc/marguerite-mysql.cnf")
SITE_ENV = Path("/etc/marguerite-site.env")
SITE_DIR = Path("/var/www/marguerite")
GATEWAY_DATA = Path("/var/lib/marguerite")
NGINX_CONF_CANDIDATES = [
    Path("/etc/nginx/sites-enabled"),
    Path("/etc/nginx/conf.d"),
]
CRITICAL_ARTIFACTS = ("db-marguerite.sql.gz", "config.tar.gz")


def _sha256(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as fh:
        for chunk in iter(lambda: fh.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


def _tar_gz(src: Path, dst: Path, exclude_names: set[str] | None = None) -> None:
    exclude_names = exclude_names or set()

    def _filter(info: tarfile.TarInfo) -> tarfile.TarInfo | None:
        # 成员路径首段是 arcname（顶层目录名），真实相对路径从第二段开始。
        parts = info.name.split("/")
        rel_first = parts[1] if len(parts) > 1 else ""
        if rel_first in exclude_names:
            return None
        return info

    with tarfile.open(dst, "w:gz") as tar:
        tar.add(src, arcname=src.name, filter=_filter)


def _run_mysqldump(dst: Path) -> None:
    cmd = [
        "mysqldump",
        "--defaults-extra-file=%s" % MYSQL_CNF,
        "--single-transaction",
        "--routines",
        "--triggers",
        "--set-gtid-purged=OFF",
        "--no-tablespaces",
        "marguerite",
    ]
    with dst.open("wb") as out:
        proc = subprocess.run(
            ["bash", "-c", "set -o pipefail; \"$@\" | gzip -1", "mysqldump-gzip", *cmd],
            stdout=out,
            stderr=subprocess.PIPE,
        )
    if proc.returncode != 0:
        raise RuntimeError("mysqldump 失败: %s" % proc.stderr.decode("utf-8", "replace")[:300])


def _collect_config(dst: Path) -> None:
    with tarfile.open(dst, "w:gz") as tar:
        for f in (SITE_ENV, MYSQL_CNF):
            if f.is_file():
                tar.add(f, arcname=f.name)
        for conf_dir in NGINX_CONF_CANDIDATES:
            if conf_dir.is_dir():
                for f in sorted(conf_dir.iterdir()):
                    if f.is_file() and "marguerite" in f.name:
                        tar.add(f, arcname="nginx/%s" % f.name)


def run_backup(with_downloads: bool, keep: int) -> tuple[Path, dict]:
    BACKUP_ROOT.mkdir(parents=True, exist_ok=True)
    stamp = datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    out_dir = BACKUP_ROOT / ("full-%s" % stamp)
    out_dir.mkdir(parents=True, exist_ok=False)

    artifacts: dict[str, dict] = {}
    warnings: list[str] = []
    fatal: list[str] = []

    def _record(name: str, path: Path) -> None:
        artifacts[name] = {
            "size": path.stat().st_size,
            "sha256": _sha256(path),
        }

    def _attempt(name: str, critical: bool, fn) -> None:
        target = out_dir / name
        try:
            fn(target)
            _record(name, target)
        except Exception as exc:  # noqa: BLE001 - 备份脚本必须如实上报而非中断其余产物
            target.unlink(missing_ok=True)
            message = "%s: %s: %s" % (name, type(exc).__name__, exc)
            if critical:
                fatal.append(message)
            else:
                warnings.append(message)

    _attempt("db-marguerite.sql.gz", True, _run_mysqldump)
    _attempt("config.tar.gz", True, _collect_config)
    if SITE_DIR.is_dir():
        _attempt("site-files.tar.gz", False,
                 lambda p: _tar_gz(SITE_DIR, p, exclude_names={"downloads"}))
        if with_downloads and (SITE_DIR / "downloads").is_dir():
            _attempt("downloads.tar.gz", False,
                     lambda p: _tar_gz(SITE_DIR / "downloads", p))
    else:
        warnings.append("site-files.tar.gz: 站点目录不存在 %s" % SITE_DIR)
    if GATEWAY_DATA.is_dir():
        _attempt("gateway-data.tar.gz", False, lambda p: _tar_gz(GATEWAY_DATA, p))
    else:
        warnings.append("gateway-data.tar.gz: 网关数据目录不存在 %s" % GATEWAY_DATA)

    manifest = {
        "created_at_utc": stamp,
        "host": os.uname().nodename,
        "with_downloads": with_downloads,
        "artifacts": artifacts,
        "warnings": warnings,
        "fatal": fatal,
        "status": "failed" if fatal else ("partial" if warnings else "ok"),
    }
    (out_dir / "manifest.json").write_text(
        json.dumps(manifest, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )

    _apply_retention(keep)
    return out_dir, manifest


def _apply_retention(keep: int) -> list[str]:
    runs = sorted(
        (p for p in BACKUP_ROOT.iterdir() if p.is_dir() and p.name.startswith("full-")),
        key=lambda p: p.name,
    )
    removed = []
    while len(runs) > max(keep, 1):
        victim = runs.pop(0)
        shutil.rmtree(victim, ignore_errors=True)
        removed.append(victim.name)
    return removed


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="Marguerite 全量容灾备份")
    parser.add_argument("--with-downloads", action="store_true",
                        help="连同 /downloads 大资产一起打包（默认不打，定时任务建议开启）")
    parser.add_argument("--keep", type=int, default=7, help="保留最近 N 次全量备份（默认 7）")
    args = parser.parse_args(argv)

    started = time.time()
    out_dir, manifest = run_backup(args.with_downloads, args.keep)
    elapsed = round(time.time() - started, 1)
    summary = {
        "backup_dir": str(out_dir),
        "status": manifest["status"],
        "elapsed_seconds": elapsed,
        "artifacts": {k: v["size"] for k, v in manifest["artifacts"].items()},
        "warnings": manifest["warnings"],
        "fatal": manifest["fatal"],
    }
    print(json.dumps(summary, ensure_ascii=False, indent=2))
    return 1 if manifest["fatal"] else 0


if __name__ == "__main__":
    raise SystemExit(main())
