#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""资产库索引进（SQLite）：给生成/剪辑产物建可查询清单。

解决的真实问题
--------------
出图、出片、剪辑版本散落在目录里，靠文件名认人：同名不同版、复制多份、找不到哪个
是最终版。本工具按**内容哈希**建索引，重复即同哈希，尺寸/时长/大小一次问清。

用法
----
  python scripts/asset_index.py --scan artifacts --db artifacts/assets.db
  python scripts/asset_index.py --db artifacts/assets.db --query image --limit 20
  python scripts/asset_index.py --db artifacts/assets.db --duplicates
  python scripts/asset_index.py --selftest
"""
import argparse
import hashlib
import sqlite3
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")

IMAGE_EXT = {".png", ".jpg", ".jpeg", ".webp", ".gif", ".bmp", ".tif", ".tiff"}
VIDEO_EXT = {".mp4", ".mov", ".mkv", ".webm", ".avi", ".m4v"}
AUDIO_EXT = {".wav", ".mp3", ".flac", ".m4a", ".ogg", ".aac"}
PSD_EXT = {".psd", ".ora", ".xcf"}

SCHEMA = """
CREATE TABLE IF NOT EXISTS assets (
  sha256 TEXT NOT NULL,
  path TEXT NOT NULL,
  kind TEXT NOT NULL,
  bytes INTEGER NOT NULL,
  width INTEGER,
  height INTEGER,
  duration REAL,
  mtime REAL NOT NULL,
  indexed_at TEXT NOT NULL,
  PRIMARY KEY (sha256, path)
);
CREATE INDEX IF NOT EXISTS idx_assets_kind ON assets(kind);
CREATE INDEX IF NOT EXISTS idx_assets_sha ON assets(sha256);
"""


def kind_of(path: Path) -> str:
    ext = path.suffix.lower()
    if ext in IMAGE_EXT:
        return "image"
    if ext in VIDEO_EXT:
        return "video"
    if ext in AUDIO_EXT:
        return "audio"
    if ext in PSD_EXT:
        return "layered"
    return "other"


def sha256_of(path: Path) -> str:
    h = hashlib.sha256()
    with open(path, "rb") as f:
        for chunk in iter(lambda: f.read(1 << 20), b""):
            h.update(chunk)
    return h.hexdigest()


def probe(path: Path, kind: str):
    """返回 (width, height, duration)。探测失败给 None，不编造数值。"""
    w = h = None
    dur = None
    if kind == "image":
        try:
            from PIL import Image
            with Image.open(path) as im:
                w, h = im.size
        except Exception:
            pass
    elif kind in ("video", "audio"):
        try:
            out = subprocess.run(
                ["ffprobe", "-v", "error", "-show_entries",
                 "stream=width,height:format=duration", "-of", "json", str(path)],
                capture_output=True, text=True, timeout=20)
            import json
            data = json.loads(out.stdout or "{}")
            streams = data.get("streams") or [{}]
            w = streams[0].get("width")
            h = streams[0].get("height")
            dur = float(data.get("format", {}).get("duration") or 0) or None
        except Exception:
            pass
    return w, h, dur


def index_dir(root: Path, db_path: Path, limit_bytes: int = 512 * 1024 * 1024) -> dict:
    con = sqlite3.connect(db_path)
    con.executescript(SCHEMA)
    now = datetime.now(timezone.utc).isoformat(timespec="seconds")
    scanned = added = skipped = 0
    for p in sorted(root.rglob("*")):
        if not p.is_file():
            continue
        # 索引自身（及其 WAL/journal）不是资产：首次建库时它就在扫描根里，
        # 不排除会把 assets.db 记成 other，污染统计。
        if p.suffix.lower() in (".db", ".sqlite", ".sqlite3", ".db-wal", ".db-shm"):
            continue
        if p.resolve() == db_path.resolve():
            continue
        scanned += 1
        try:
            size = p.stat().st_size
        except OSError:
            continue
        if size == 0 or size > limit_bytes:
            skipped += 1
            continue
        kind = kind_of(p)
        digest = sha256_of(p)
        w, h, dur = probe(p, kind)
        con.execute(
            "INSERT OR REPLACE INTO assets(sha256,path,kind,bytes,width,height,duration,mtime,indexed_at)"
            " VALUES(?,?,?,?,?,?,?,?,?)",
            (digest, str(p), kind, size, w, h, dur, p.stat().st_mtime, now))
        added += 1
    con.commit()
    total = con.execute("SELECT COUNT(*) FROM assets").fetchone()[0]
    kinds = dict(con.execute("SELECT kind, COUNT(*) FROM assets GROUP BY kind").fetchall())
    con.close()
    return {"scanned": scanned, "indexed": added, "skipped": skipped,
            "rows": total, "kinds": kinds, "db": str(db_path)}


def query(db_path: Path, kind: str | None, limit: int) -> list:
    con = sqlite3.connect(db_path)
    if kind:
        rows = con.execute(
            "SELECT kind,bytes,width,height,duration,path FROM assets WHERE kind=? "
            "ORDER BY mtime DESC LIMIT ?", (kind, limit)).fetchall()
    else:
        rows = con.execute(
            "SELECT kind,bytes,width,height,duration,path FROM assets "
            "ORDER BY mtime DESC LIMIT ?", (limit,)).fetchall()
    con.close()
    return rows


def duplicates(db_path: Path) -> list:
    con = sqlite3.connect(db_path)
    rows = con.execute(
        "SELECT sha256, COUNT(*) c, GROUP_CONCAT(path, ' | ') FROM assets "
        "GROUP BY sha256 HAVING c > 1 ORDER BY c DESC").fetchall()
    con.close()
    return rows


def selftest() -> int:
    import tempfile
    from PIL import Image
    ok = True
    tmp = Path(tempfile.mkdtemp(prefix="asset-index-"))
    (tmp / "img").mkdir()
    (tmp / "vid").mkdir()
    (tmp / "psd").mkdir()
    Image.new("RGB", (64, 32), (10, 20, 30)).save(tmp / "img" / "a.png")
    Image.new("RGB", (32, 16), (200, 100, 50)).save(tmp / "img" / "b.jpg")
    (tmp / "img" / "a-copy.png").write_bytes((tmp / "img" / "a.png").read_bytes())
    (tmp / "psd" / "x.psd").write_bytes(b"8BPS" + b"\x00" * 64)

    db = tmp / "assets.db"
    res = index_dir(tmp, db)
    print(f"[1] index -> {res}")
    if res["indexed"] != 4 or res["kinds"].get("image") != 3 or res["kinds"].get("layered") != 1:
        print("[FAIL] 索引计数不符（期望 image=3 layered=1，共 4）")
        ok = False
    else:
        print("[PASS] 四份资产按类型入库（图片 3 / 分层 1）")

    dups = duplicates(db)
    print(f"[2] duplicates -> {len(dups)} group(s)")
    if len(dups) != 1 or dups[0][1] != 2:
        print("[FAIL] 内容哈希去重未识别 a.png 与 a-copy.png")
        ok = False
    else:
        print("[PASS] 复制件被同哈希识别为一组重复")

    rows = query(db, "image", 10)
    with_size = [r for r in rows if r[2] and r[3]]
    print(f"[3] query image rows={len(rows)} with_size={len(with_size)}")
    if len(rows) != 3 or not with_size:
        print("[FAIL] 查询或尺寸探测不完整")
        ok = False
    else:
        print("[PASS] 按类型查询可用，且尺寸已探测")

    print("SELFTEST_RESULT=" + ("PASS" if ok else "FAIL"))
    print("ARTIFACTS=" + str(tmp))
    return 0 if ok else 1


def main() -> int:
    ap = argparse.ArgumentParser(description="生成资产索引（SQLite）")
    ap.add_argument("--scan")
    ap.add_argument("--db", default="artifacts/assets.db")
    ap.add_argument("--query", choices=["image", "video", "audio", "layered", "other"])
    ap.add_argument("--duplicates", action="store_true")
    ap.add_argument("--limit", type=int, default=20)
    ap.add_argument("--selftest", action="store_true")
    args = ap.parse_args()
    if args.selftest:
        return selftest()
    db = Path(args.db)
    db.parent.mkdir(parents=True, exist_ok=True)
    if args.scan:
        res = index_dir(Path(args.scan), db)
        print(res)
        return 0
    if args.duplicates:
        for sha, count, paths in duplicates(db):
            print(f"{sha[:12]} x{count} {paths}")
        return 0
    if args.query:
        for kind, size, w, h, dur, path in query(db, args.query, args.limit):
            dims = f"{w}x{h}" if w and h else "-"
            print(f"{kind:7} {size:>10} {dims:>10} {dur or '-'} {path}")
        return 0
    ap.error("需要 --scan / --query / --duplicates / --selftest 之一")
    return 2


if __name__ == "__main__":
    sys.exit(main())
