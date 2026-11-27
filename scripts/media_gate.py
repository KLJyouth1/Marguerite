#!/usr/bin/env python
"""媒体交付门禁：给「成片能不能过」一个可执行判据，而不是靠人记得去抽查。

与 film_qc.py 的分工：
- film_qc 是**体检仪**（报告读数、给建议）；
- media_gate 是**闸门**（只回答 PASS/FAIL，退出码给 CI 用），并把可判死的项固定下来。

只判可判死的项：文件存在且非空、可解码、时长>0、分辨率下限、冻结、黑场/全糊、闪变、
单镜素材内的跳切。**不判**语义（回头/眼神/表演），那需要视觉语言模型，交了也不许冒充。

用法：
    python scripts/media_gate.py artifacts/studio-acceptance/ferry-10s.mp4
    python scripts/media_gate.py artifacts/studio-acceptance --min-width 1280 --require-audio
    python scripts/media_gate.py clip.mp4 --single-shot --json
退出码：0 全过；1 有失败项；2 参数/环境错误。
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")

sys.path.insert(0, str(Path(__file__).resolve().parent))
import film_qc  # noqa: E402

VIDEO_SUFFIXES = {".mp4", ".mov", ".mkv", ".webm", ".m4v"}


def collect(targets: list[str]) -> list[Path]:
    out: list[Path] = []
    for raw in targets:
        path = Path(raw)
        if path.is_dir():
            out.extend(sorted(p for p in path.rglob("*") if p.suffix.lower() in VIDEO_SUFFIXES))
        else:
            out.append(path)
    return out


def check_one(
    path: Path,
    *,
    min_width: int,
    min_duration: float,
    require_audio: bool,
    single_shot: bool,
    max_freeze: float,
    max_flicker: float,
    min_sharpness: float,
) -> dict:
    result: dict = {"path": str(path), "checks": [], "failures": []}

    def add(name: str, ok: bool, detail: str = "") -> None:
        result["checks"].append({"name": name, "ok": ok, "detail": detail})
        if not ok:
            result["failures"].append(f"{name}{('：' + detail) if detail else ''}")

    if not path.is_file():
        add("文件存在", False, "找不到文件")
        return result
    size = path.stat().st_size
    add("文件非空", size > 0, f"{size} B")

    try:
        report = film_qc.technical_report(path)
    except SystemExit as exc:  # 解码失败
        add("可解码", False, str(exc))
        return result
    add("可解码", True, f"{report.width}x{report.height} {report.duration_sec:.2f}s")

    add("时长", report.duration_sec >= min_duration, f"{report.duration_sec:.2f}s ≥ {min_duration}s")
    add("宽度", report.width >= min_width, f"{report.width} ≥ {min_width}")

    freeze_total = sum(b - a for a, b in report.freeze_segments)
    add("无冻结", freeze_total <= max_freeze, f"冻结合计 {freeze_total:.2f}s ≤ {max_freeze}s")

    add("非全黑/全糊", report.sharpness_min >= 6.0, f"最低清晰度 {report.sharpness_min:.1f}")
    add("整体清晰度", report.sharpness_median >= min_sharpness, f"中位 {report.sharpness_median:.1f} ≥ {min_sharpness}")
    add("闪变", report.flicker_index <= max_flicker, f"{report.flicker_index:.4f} ≤ {max_flicker}")

    if single_shot:
        add("单镜无跳切", not report.cut_points, f"切点 {report.cut_points or '无'}")

    if require_audio:
        audio = film_qc.audio_report(path)
        add("含音轨", bool(audio.get("hasAudio")), str(audio))

    return result


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="媒体交付门禁")
    parser.add_argument("targets", nargs="+", help="视频文件或目录")
    parser.add_argument("--min-width", type=int, default=640)
    parser.add_argument("--min-duration", type=float, default=1.0)
    parser.add_argument("--require-audio", action="store_true")
    parser.add_argument("--single-shot", action="store_true", help="断言单镜素材（出现跳切即失败）")
    parser.add_argument("--max-freeze", type=float, default=0.4)
    parser.add_argument("--max-flicker", type=float, default=0.20)
    parser.add_argument("--min-sharpness", type=float, default=12.0)
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)

    files = collect(args.targets)
    if not files:
        print("没有找到可检查的视频文件")
        return 2

    results = [
        check_one(
            path,
            min_width=args.min_width,
            min_duration=args.min_duration,
            require_audio=args.require_audio,
            single_shot=args.single_shot,
            max_freeze=args.max_freeze,
            max_flicker=args.max_flicker,
            min_sharpness=args.min_sharpness,
        )
        for path in files
    ]

    failed = [r for r in results if r["failures"]]
    if args.json:
        print(json.dumps({"results": results, "failed": len(failed), "total": len(results)},
                         ensure_ascii=False, indent=2))
    else:
        for r in results:
            name = Path(r["path"]).name
            if r["failures"]:
                print(f"[FAIL] {name}")
                for reason in r["failures"]:
                    print(f"       - {reason}")
            else:
                passed = ", ".join(c["name"] for c in r["checks"])
                print(f"[PASS] {name}  ({len(r['checks'])} 项)")
        print(f"\n媒体门禁：{len(results) - len(failed)}/{len(results)} 通过")

    return 0 if not failed else 1


if __name__ == "__main__":
    raise SystemExit(main())
