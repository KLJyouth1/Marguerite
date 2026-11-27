#!/usr/bin/env python3
"""D-2 · website/ ↔ platform/web/ 漂移门禁（挂 verify.sh --website 轴）。

判据：
1. website/ 下每个文件（除 DENY_OVERWRITE 所列平台专属路径）必须在 platform/web/ 存在且 SHA256 一致；
2. 平台专属路径必须仍然存在（play/ 三游戏入口、assets/app.css、assets/app.js、docs.html）。
失败打印差异清单并 exit 1；`--write` 不在本脚本职责内（写入只走 sync-website-to-platform.py）。
"""
from __future__ import annotations

import hashlib
import sys
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")

REPO = Path(__file__).resolve().parent.parent
WEBSITE = REPO / "website"
PLATFORM_WEB = REPO / "platform" / "web"

DENY_OVERWRITE = {
    "docs.html",
    "assets/app.css",
    "assets/app.js",
    "play/",
}

PLATFORM_REQUIRED = [
    "play/riftstrike/index.html",
    "assets/app.css",
    "assets/app.js",
    "docs.html",
]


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
    if not WEBSITE.is_dir() or not PLATFORM_WEB.is_dir():
        print("FATAL: website/ 或 platform/web 不存在")
        return 2
    missing: list[str] = []
    drifted: list[str] = []
    checked = 0
    for src in sorted(WEBSITE.rglob("*")):
        if not src.is_file():
            continue
        rel = src.relative_to(WEBSITE).as_posix()
        if is_denied(rel):
            continue
        checked += 1
        dst = PLATFORM_WEB / rel
        if not dst.exists():
            missing.append(rel)
        elif sha256_of(dst) != sha256_of(src):
            drifted.append(rel)
    platform_missing = [p for p in PLATFORM_REQUIRED if not (PLATFORM_WEB / p).exists()]

    print(f"[check-website-platform-sync] checked={checked} missing={len(missing)} drifted={len(drifted)}")
    for rel in (missing + drifted)[:20]:
        print(f"  DRIFT: {rel}")
    for p in platform_missing:
        print(f"  PLATFORM-LOST: {p}")
    if missing or drifted or platform_missing:
        print("RESULT: FAIL — 运行 python scripts/sync-website-to-platform.py 同步")
        return 1
    print("RESULT: PASS — platform/web 与 website/ 单源一致，平台专属路径完整")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
