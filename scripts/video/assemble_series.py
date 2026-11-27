#!/usr/bin/env python3
"""Assemble the 30 generated shots into a real 65-second concept reel.

Requires all EP01..EP30 MP4s to exist.  Adds a title card, an honest end card,
synthetic rain/drone ambience, and a 5x6 contact sheet.  It does not create
frames or motion: every shot is an actual AnimateDiff render.
"""
from __future__ import annotations

import json
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parents[2]
FFMPEG = Path(r"C:\ProgramData\chocolatey\bin\ffmpeg.exe")
FFPROBE = Path(r"C:\ProgramData\chocolatey\bin\ffprobe.exe")
SHOTS = ROOT / "deliverables" / "media-1116" / "ai-series" / "shots"
OUT = ROOT / "deliverables" / "media-1116" / "ai-series"
MANIFEST = ROOT / "scripts" / "video" / "series_manifest.json"
FONT = r"C\:/Windows/Fonts/msyh.ttc"
FPS = 8
W, H = 640, 360


def run(cmd: list[str]) -> None:
    print("[ffmpeg]", " ".join(cmd[:8]), "...", flush=True)
    proc = subprocess.run(cmd, cwd=str(ROOT))
    if proc.returncode != 0:
        raise SystemExit(f"ffmpeg failed: {proc.returncode}")


def probe(path: Path) -> dict:
    out = subprocess.check_output(
        [
            str(FFPROBE),
            "-v", "error",
            "-show_entries", "stream=codec_type,codec_name,width,height,r_frame_rate,nb_frames",
            "-show_entries", "format=duration,size",
            "-of", "json",
            str(path),
        ],
        text=True,
    )
    return json.loads(out)


def title_card(path: Path, end: bool) -> None:
    if end:
        lines = [
            ("本片是 30 集概念镜头总览", 34, 118),
            ("每集 2 秒，不是 30 集正片", 20, 178),
            ("AnimateDiff-Lightning · 本地 RTX 3050 Ti", 16, 220),
        ]
    else:
        lines = [
            ("雾 港 来 信", 48, 105),
            ("1937 · SHANGHAI", 20, 175),
            ("30 集概念镜头 · 每集 2 秒", 18, 215),
        ]
    filters = ["format=yuv420p"]
    for text, size, y in lines:
        filters.append(
            f"drawtext=fontfile='{FONT}':text='{text}':fontcolor=white:fontsize={size}:"
            f"x=(w-text_w)/2:y={y}:shadowcolor=black@0.8:shadowx=2:shadowy=2"
        )
    run(
        [
            str(FFMPEG), "-v", "error", "-y",
            "-f", "lavfi", "-i", f"color=c=0x05080a:s={W}x{H}:r={FPS}:d=2.5",
            "-vf", ",".join(filters),
            "-c:v", "libx264", "-preset", "medium", "-crf", "18",
            "-pix_fmt", "yuv420p", "-r", str(FPS),
            str(path),
        ]
    )


def main() -> int:
    data = json.loads(MANIFEST.read_text(encoding="utf-8"))
    shots = data["shots"]
    missing = [s["id"] for s in shots if not (SHOTS / f"{s['id']}.mp4").is_file()]
    if missing:
        print(f"[FAIL] missing shots: {missing}", file=sys.stderr)
        return 2

    OUT.mkdir(parents=True, exist_ok=True)
    work = OUT / "build"
    work.mkdir(exist_ok=True)
    title = work / "title.mp4"
    end = work / "end.mp4"
    title_card(title, end=False)
    title_card(end, end=True)

    concat = work / "concat.txt"
    entries = [title] + [SHOTS / f"{s['id']}.mp4" for s in shots] + [end]
    concat.write_text(
        "\n".join(f"file '{p.as_posix()}'" for p in entries) + "\n",
        encoding="utf-8",
    )

    silent = work / "silent.mp4"
    run(
        [
            str(FFMPEG), "-v", "error", "-y",
            "-f", "concat", "-safe", "0", "-i", str(concat),
            "-c:v", "libx264", "-preset", "medium", "-crf", "18",
            "-pix_fmt", "yuv420p", "-r", str(FPS),
            str(silent),
        ]
    )

    audio = work / "ambience.m4a"
    run(
        [
            str(FFMPEG), "-v", "error", "-y",
            "-f", "lavfi", "-i", "anoisesrc=color=pink:amplitude=0.8:duration=66",
            "-f", "lavfi", "-i", "sine=frequency=55:duration=66",
            "-filter_complex",
            "[0:a]highpass=f=180,lowpass=f=1600,volume=0.5[rain];"
            "[1:a]volume=0.10[drone];"
            "[rain][drone]amix=inputs=2:duration=longest:normalize=0,"
            "afade=t=in:st=0:d=1.5,afade=t=out:st=63:d=3[a]",
            "-map", "[a]", "-c:a", "aac", "-b:a", "128k",
            str(audio),
        ]
    )

    final = OUT / "雾港来信_30集概念总览_65s.mp4"
    run(
        [
            str(FFMPEG), "-v", "error", "-y",
            "-i", str(silent), "-i", str(audio),
            "-map", "0:v:0", "-map", "1:a:0",
            "-c:v", "copy", "-c:a", "aac", "-b:a", "128k",
            "-shortest", "-movflags", "+faststart",
            str(final),
        ]
    )

    info = probe(final)
    print(json.dumps(info, ensure_ascii=False, indent=2))

    sheet = OUT / "雾港来信_30集概念总览_contact.png"
    select = "+".join(f"eq(n,{int((2.5 + i * 2 + 0.6) * FPS)})" for i in range(30))
    run(
        [
            str(FFMPEG), "-v", "error", "-y",
            "-i", str(final),
            "-vf", f"select='{select}',scale=192:108,tile=5x6",
            "-frames:v", "1",
            str(sheet),
        ]
    )

    evidence = {
        "series": data["series"],
        "shots": len(shots),
        "duration_seconds": float(info["format"]["duration"]),
        "size_bytes": int(info["format"]["size"]),
        "video": info["streams"][0],
        "audio_codec": next(
            (s for s in info["streams"] if s.get("codec_type") == "audio"), None
        ),
        "boundary": "30 集概念镜头，每集 2 秒；不是 30 集正片",
        "shots_dir": str(SHOTS),
        "final": str(final),
        "contact_sheet": str(sheet),
    }
    (OUT / "30集概念总览_evidence.json").write_text(
        json.dumps(evidence, ensure_ascii=False, indent=2), encoding="utf-8"
    )
    print("[OK]", final, final.stat().st_size, "bytes")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
