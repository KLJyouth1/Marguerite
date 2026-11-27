#!/usr/bin/env python3
"""Generate the 30-shot concept reel from series_manifest.json.

Each shot is a separate 2-second AnimateDiff-Lightning run so a failure cannot
destroy the whole batch and an interrupted run can resume by skipping existing
non-empty MP4s.  The model is reloaded per shot (~15 s); generation itself is
~75-100 s on the 4 GB RTX 3050 Ti.

Usage:
  .venv-video14/Scripts/python.exe scripts/video/build_series.py --start 1 --end 10
"""
from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import time
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
PYTHON = ROOT / ".venv-video14" / "Scripts" / "python.exe"
WORKER = ROOT / "scripts" / "video" / "local_animatediff.py"
MANIFEST = ROOT / "scripts" / "video" / "series_manifest.json"
SHOTS = ROOT / "deliverables" / "media-1116" / "ai-series" / "shots"
LOGS = ROOT / "artifacts" / "ai-series-generation"


def main() -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--start", type=int, default=1, help="1-based inclusive")
    ap.add_argument("--end", type=int, default=30, help="1-based inclusive")
    ap.add_argument("--force", action="store_true")
    ap.add_argument("--width", type=int, default=640)
    ap.add_argument("--height", type=int, default=360)
    ap.add_argument("--frames", type=int, default=16)
    ap.add_argument("--steps", type=int, default=4)
    ap.add_argument("--fps", type=int, default=8)
    ap.add_argument("--offload", default="model")
    args = ap.parse_args()

    data = json.loads(MANIFEST.read_text(encoding="utf-8"))
    shots = data["shots"]
    if not (1 <= args.start <= args.end <= len(shots)):
        print(f"range must be within 1..{len(shots)}", file=sys.stderr)
        return 2
    if not PYTHON.is_file():
        print(f"missing interpreter: {PYTHON}", file=sys.stderr)
        return 2

    SHOTS.mkdir(parents=True, exist_ok=True)
    LOGS.mkdir(parents=True, exist_ok=True)
    env = os.environ.copy()
    env.setdefault("HF_ENDPOINT", "https://hf-mirror.com")
    env.setdefault("HF_HUB_DISABLE_TELEMETRY", "1")
    env.setdefault("PYTHONIOENCODING", "utf-8")
    env.setdefault("PYTORCH_CUDA_ALLOC_CONF", "max_split_size_mb:128")

    ok = failed = skipped = 0
    started_all = time.time()
    for index in range(args.start - 1, args.end):
        shot = shots[index]
        out = SHOTS / f"{shot['id']}.mp4"
        if out.is_file() and out.stat().st_size > 20_000 and not args.force:
            print(f"[SKIP] {shot['id']} {out.stat().st_size} bytes", flush=True)
            skipped += 1
            continue
        log = LOGS / f"{shot['id']}.log"
        cmd = [
            str(PYTHON),
            str(WORKER),
            "--prompt", shot["prompt"],
            "--output", str(out),
            "--width", str(args.width),
            "--height", str(args.height),
            "--frames", str(args.frames),
            "--steps", str(args.steps),
            "--fps", str(args.fps),
            "--seed", str(shot["seed"]),
            "--offload", args.offload,
        ]
        started = time.time()
        print(f"[RUN ] {shot['id']} {shot['title']}", flush=True)
        with log.open("w", encoding="utf-8") as fh:
            proc = subprocess.run(
                cmd,
                cwd=str(ROOT),
                env=env,
                stdout=fh,
                stderr=subprocess.STDOUT,
                text=True,
            )
        elapsed = time.time() - started
        if proc.returncode == 0 and out.is_file() and out.stat().st_size > 20_000:
            ok += 1
            print(
                f"[OK  ] {shot['id']} {out.stat().st_size} bytes in {elapsed:.0f}s",
                flush=True,
            )
        else:
            failed += 1
            tail = "\n".join(log.read_text(encoding="utf-8", errors="replace").splitlines()[-12:])
            print(f"[FAIL] {shot['id']} rc={proc.returncode} in {elapsed:.0f}s\n{tail}", flush=True)

    print(
        f"SUMMARY ok={ok} failed={failed} skipped={skipped} "
        f"elapsed={time.time() - started_all:.0f}s",
        flush=True,
    )
    return 0 if failed == 0 else 1


if __name__ == "__main__":
    raise SystemExit(main())
