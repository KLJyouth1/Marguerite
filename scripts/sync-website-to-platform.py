#!/usr/bin/env python3
"""D-1 · website/ → platform/web/ 同步（唯一官网系统，方案 §3.2 D-A1）。

规则（与 artifacts/autoclaw-recon-2026-11-27/10-总改进方案.md §3.2 一致）：
- website/ 是唯一站点源；platform/web 是构建产物。
- 平台专属（DENY_OVERWRITE）：play/**（三款游戏构建产物）、assets/app.css、assets/app.js（运营壳脚本）、
  docs.html（平台运营部署文档，与 website 的技术规格文档同路径不同语义——单站导航统一时再合并）。
- 首次运行前把 platform/web 完整备份到 _Marguerite-archive/platform-web-pre-sync-<ts>/。
- 幂等：重复运行只做增量覆盖。

用法：python scripts/sync-website-to-platform.py [--dry-run]
"""
from __future__ import annotations

import argparse
import hashlib
import shutil
import sys
import time
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")

REPO = Path(__file__).resolve().parent.parent
WEBSITE = REPO / "website"
PLATFORM_WEB = REPO / "platform" / "web"
ARCHIVE = REPO.parent / "_Marguerite-archive"

# 平台专属：永不从 website 覆盖（相对 platform/web 的路径，目录以 / 结尾）
DENY_OVERWRITE = {
    "docs.html",
    "assets/app.css",
    "assets/app.js",
    "play/",
}


def sha256_of(p: Path) -> str:
    h = hashlib.sha256()
    with open(p, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def is_denied(rel: str) -> bool:
    for d in DENY_OVERWRITE:
        if d.endswith("/"):
            if rel.startswith(d):
                return True
        elif rel == d:
            return True
    return False


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--dry-run", action="store_true")
    args = ap.parse_args()

    if not WEBSITE.is_dir() or not PLATFORM_WEB.is_dir():
        print("FATAL: website/ 或 platform/web 不存在")
        return 2

    # 1) 首次备份
    backup = ARCHIVE / f"platform-web-pre-sync-{time.strftime('%Y%m%d-%H%M%S')}"
    if not backup.exists():
        if args.dry_run:
            print(f"[dry-run] 将备份 platform/web -> {backup}")
        else:
            ARCHIVE.mkdir(parents=True, exist_ok=True)
            shutil.copytree(PLATFORM_WEB, backup)
            print(f"backup: platform/web -> {backup}")

    # 2) 同步
    copied = skipped_denied = unchanged = 0
    for src in sorted(WEBSITE.rglob("*")):
        if not src.is_file():
            continue
        rel = src.relative_to(WEBSITE).as_posix()
        if is_denied(rel):
            skipped_denied += 1
            continue
        dst = PLATFORM_WEB / rel
        if dst.exists() and sha256_of(dst) == sha256_of(src):
            unchanged += 1
            continue
        if args.dry_run:
            print(f"would copy: {rel}")
        else:
            dst.parent.mkdir(parents=True, exist_ok=True)
            shutil.copy2(src, dst)
        copied += 1
    print(f"synced: copied={copied} unchanged={unchanged} denied={skipped_denied}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
