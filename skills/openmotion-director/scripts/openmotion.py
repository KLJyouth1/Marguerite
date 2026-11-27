#!/usr/bin/env python3
# -*- coding: utf-8 -*-
"""OpenMotion 适配器：把“高级/丝滑/震撼”编译成可观察动作，并审实际视频是否真的在动。

子命令：
  compile  brief.json [--out plan.json]   结构校验 + 生成可执行的镜头/提示词包
  audit    video.mp4  [--out report.json] 从真实帧计算运动覆盖率、死静段落、镜头运动 vs 主体运动
  selftest                                用 ffmpeg 合成静止/运动两段素材，自检审片器

只依赖 Python 标准库 + 系统 ffmpeg/ffprobe。没有 ffmpeg 时 audit 明确失败，不伪造分数。
所有输出 UTF-8 JSON；退出码 0=pass/warn，2=fail，1=输入/环境错误。
"""

from __future__ import annotations

import argparse
import json
import math
import os
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass
from pathlib import Path
from typing import Any, Dict, Iterable, List, Optional, Sequence, Tuple

# 只表示气质、不表示可观察变化的词。单独出现时不足以指导运动。
ADJECTIVE_ONLY = {
    "高级",
    "高级感",
    "丝滑",
    "震撼",
    "科技感",
    "未来感",
    "大气",
    "唯美",
    "有质感",
    "电影感",
    "酷炫",
    "动感",
    "温暖",
    "治愈",
    "精致",
    "简约",
}

# 可观察动作的最小线索。不是要求必须用这些词，而是拒绝“只有形容词”。
ACTION_CUES = {
    "从",
    "到",
    "变成",
    "展开",
    "收拢",
    "亮起",
    "熄灭",
    "进入",
    "离开",
    "推进",
    "拉远",
    "旋转",
    "翻转",
    "落下",
    "升起",
    "打开",
    "合上",
    "出现",
    "消失",
    "穿过",
    "跟随",
    "停住",
    "加速",
    "减速",
    "切换",
    "连接到",
    "组成",
    "拆开",
    "放大",
    "缩小",
    "移动",
    "转向",
    "抬头",
    "眨眼",
    "点亮",
    "扫过",
    "生长",
}

MIN_BEATS = 3


def _utf8_stdio() -> None:
    for stream in (sys.stdout, sys.stderr):
        try:
            stream.reconfigure(encoding="utf-8")  # type: ignore[attr-defined]
        except Exception:
            pass


def _read_json(path: Path) -> Any:
    return json.loads(path.read_text(encoding="utf-8-sig"))


def _write_json(path: Optional[Path], payload: Dict[str, Any]) -> None:
    text = json.dumps(payload, ensure_ascii=False, indent=2)
    if path is None:
        print(text)
    else:
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text + "\n", encoding="utf-8")
        print(f"wrote {path}")


def has_observable_change(text: str) -> bool:
    text = (text or "").strip()
    if len(text) < 4:
        return False
    if text in ADJECTIVE_ONLY:
        return False
    # “从 A 到 B”“A→B”本身就是可观察变化。
    if "→" in text or "->" in text or ("从" in text and "到" in text):
        return True
    if "由" in text and ("变成" in text or "变" in text):
        return True
    return any(cue in text for cue in ACTION_CUES)


def _issue(severity: str, code: str, message: str, beat: Optional[int] = None) -> Dict[str, Any]:
    row: Dict[str, Any] = {"severity": severity, "code": code, "message": message}
    if beat is not None:
        row["beat"] = beat
    return row


@dataclass
class Beat:
    at_s: float
    subject: str
    change: str
    viewer_gain: str
    camera: str
    sound: str
    duration_s: Optional[float] = None


def parse_brief(raw: Dict[str, Any]) -> Tuple[List[Beat], List[Dict[str, Any]]]:
    issues: List[Dict[str, Any]] = []
    rows = raw.get("beats")
    if not isinstance(rows, list) or not rows:
        return [], [_issue("fail", "beats_missing", "brief 必须包含非空 beats 数组")]
    beats: List[Beat] = []
    for i, row in enumerate(rows):
        if not isinstance(row, dict):
            issues.append(_issue("fail", "beat_type", "beat 必须是对象", i))
            continue
        try:
            at = float(row.get("at_s", row.get("at", 0)))
        except (TypeError, ValueError):
            issues.append(_issue("fail", "beat_time", "at_s 必须是数字", i))
            at = 0.0
        beats.append(
            Beat(
                at_s=at,
                subject=str(row.get("subject", "")).strip(),
                change=str(row.get("change", "")).strip(),
                viewer_gain=str(row.get("viewer_gain", row.get("gain", ""))).strip(),
                camera=str(row.get("camera", "")).strip(),
                sound=str(row.get("sound", "")).strip(),
                duration_s=(
                    float(row["duration_s"])
                    if isinstance(row.get("duration_s"), (int, float))
                    else None
                ),
            )
        )
    return beats, issues


def compile_brief(raw: Dict[str, Any]) -> Dict[str, Any]:
    """把创作简报编译成可执行动作脚本；不合规就明确失败。"""
    issues: List[Dict[str, Any]] = []
    title = str(raw.get("title", "")).strip()
    promise = str(raw.get("promise", "")).strip()
    audience = str(raw.get("audience", "")).strip()
    try:
        duration = float(raw.get("duration_s", 0))
    except (TypeError, ValueError):
        duration = 0.0

    if not title:
        issues.append(_issue("fail", "title_missing", "title 不能为空"))
    if duration <= 0:
        issues.append(_issue("fail", "duration_invalid", "duration_s 必须大于 0"))
    if not promise:
        issues.append(_issue("fail", "promise_missing", "promise 不能为空：写“观众将经历怎样的变化”"))
    elif not has_observable_change(promise):
        issues.append(
            _issue(
                "fail",
                "promise_adjective_only",
                "promise 只有气质词，没有可观察变化；改成“观众从 X 经历到 Y”",
            )
        )

    beats, parse_issues = parse_brief(raw)
    issues.extend(parse_issues)
    if len(beats) < MIN_BEATS:
        issues.append(
            _issue("fail", "too_few_beats", f"至少 {MIN_BEATS} 个动作短句，当前 {len(beats)}")
        )
    if beats:
        if abs(beats[0].at_s) > 1e-6:
            issues.append(_issue("fail", "first_beat_not_zero", "第一个 beat 必须在 0 秒", 0))
        for i, beat in enumerate(beats):
            if not beat.subject:
                issues.append(_issue("fail", "subject_missing", "subject 不能为空", i))
            if not beat.change:
                issues.append(_issue("fail", "change_missing", "change 不能为空", i))
            elif not has_observable_change(beat.change):
                issues.append(
                    _issue(
                        "fail",
                        "change_not_observable",
                        "change 必须是可观察事件（谁/什么，从什么状态到什么状态），不能只写气质词",
                        i,
                    )
                )
            if not beat.viewer_gain:
                issues.append(
                    _issue(
                        "warn",
                        "viewer_gain_missing",
                        "viewer_gain 为空：写清观众因此获得什么理解或感受",
                        i,
                    )
                )
            if beat.duration_s is not None and beat.duration_s <= 0:
                issues.append(_issue("fail", "beat_duration", "duration_s 必须大于 0", i))
        for i in range(1, len(beats)):
            if beats[i].at_s <= beats[i - 1].at_s:
                issues.append(
                    _issue(
                        "fail",
                        "beat_order",
                        "beat 时间必须严格递增（同一时刻只留一个主事件）",
                        i,
                    )
                )
        if duration > 0 and beats[-1].at_s >= duration:
            issues.append(
                _issue("fail", "beat_out_of_range", "最后一个 beat 必须早于总时长", len(beats) - 1)
            )
        late = [
            b
            for b in beats
            if duration > 0 and b.at_s >= duration * 0.5 and has_observable_change(b.change)
        ]
        if duration > 4 and not late:
            issues.append(
                _issue(
                    "fail",
                    "no_late_event",
                    "后半段没有可观察事件：不要用标题/Logo/缓慢推近填满时间",
                )
            )
        changes = [b.change for b in beats if b.change]
        if len(changes) != len(set(changes)):
            issues.append(
                _issue(
                    "warn",
                    "duplicate_change",
                    "多个 beat 的 change 完全相同：后续应推进，而不是重复同一入场",
                )
            )
        for i in range(1, len(beats)):
            gap = beats[i].at_s - beats[i - 1].at_s
            if gap > max(4.0, duration * 0.35):
                issues.append(
                    _issue(
                        "warn",
                        "long_gap",
                        f"两个事件间隔 {gap:.1f}s；确认这段时间有持续发展，而不是空转",
                        i,
                    )
                )

    fails = sum(1 for i in issues if i["severity"] == "fail")
    warns = sum(1 for i in issues if i["severity"] == "warn")
    verdict = "fail" if fails else ("warn" if warns else "pass")

    prompt = build_prompt(title, promise, audience, duration, beats)
    plan = {
        "title": title,
        "duration_s": duration,
        "audience": audience,
        "promise": promise,
        "beats": [
            {
                "at_s": b.at_s,
                "duration_s": b.duration_s,
                "subject": b.subject,
                "change": b.change,
                "viewer_gain": b.viewer_gain,
                "camera": b.camera,
                "sound": b.sound,
            }
            for b in beats
        ],
    }
    return {
        "verdict": verdict,
        "issues": issues,
        "fails": fails,
        "warns": warns,
        "plan": plan,
        "prompt": prompt,
        "review_checklist": [
            "关键段落是否发生了可观察变化，而不是整块素材滑入后等待？",
            "变化是否发生在承载意义的主体上，而不是只移动展示容器？",
            "后半段是否仍有值得观看的事件与可辨认落点？",
            "镜头运动是否服务于事件，而不是无理由环绕/推近？",
            "声音是否锚定接触、到位、语义替换等感知事件？",
            "实际播放是否成立（抽帧与静态描述不能替代实时观看）？",
        ],
    }


def build_prompt(
    title: str, promise: str, audience: str, duration: float, beats: Sequence[Beat]
) -> str:
    lines: List[str] = []
    lines.append(f"生成一支 {duration:g} 秒视频《{title}》。")
    if audience:
        lines.append(f"受众：{audience}。")
    if promise:
        lines.append(f"观众应经历的变化：{promise}。")
    lines.append("")
    lines.append("按以下动作脚本组织画面，不要用静态排版加通用入场代替运动：")
    for i, b in enumerate(beats, 1):
        span = f"{b.at_s:g}s"
        if b.duration_s:
            span += f"–{b.at_s + b.duration_s:g}s"
        line = f"{i}. {span}｜{b.subject}：{b.change}"
        if b.viewer_gain:
            line += f"；观看收益：{b.viewer_gain}"
        if b.camera:
            line += f"；镜头：{b.camera}"
        if b.sound:
            line += f"；声音：{b.sound}"
        lines.append(line)
    lines.append("")
    lines.append("硬约束：")
    lines.append("- 每个镜头都要有可观察的主体变化；只有位移、缩放、透明度变化时，确认它揭示了关系而不是仅重排版。")
    lines.append("- 镜头运动必须有理由，并让关键变化在可读景别完成；不要用持续漂移填满时长。")
    lines.append("- 后半段必须有新事件或结果落点；不要用标题、Logo 或缓慢推近代替发展。")
    lines.append("- 文字避开主要运动；动作结束后保留可读状态。")
    lines.append("- 不伪造产品行为或数据；概念示意要明确标注。")
    return "\n".join(lines)


# ───────────────────────────── 实际视频审片 ─────────────────────────────


def find_binary(name: str) -> Optional[str]:
    env = os.environ.get(f"MARGUERITE_{name.upper()}")
    if env and Path(env).exists():
        return env
    found = shutil.which(name)
    if found:
        return found
    candidates = [
        Path(r"C:\ffmpeg\bin") / f"{name}.exe",
        Path(r"D:\ffmpeg\bin") / f"{name}.exe",
        Path(r"C:\Program Files\ffmpeg\bin") / f"{name}.exe",
    ]
    for c in candidates:
        if c.exists():
            return str(c)
    return None


def probe_video(video: Path) -> Dict[str, Any]:
    ffprobe = find_binary("ffprobe")
    if not ffprobe:
        raise RuntimeError("找不到 ffprobe：请安装 ffmpeg 或设置 MARGUERITE_FFPROBE")
    cmd = [
        ffprobe,
        "-v",
        "error",
        "-select_streams",
        "v:0",
        "-show_entries",
        "stream=width,height,duration,r_frame_rate,nb_frames",
        "-show_entries",
        "format=duration",
        "-of",
        "json",
        str(video),
    ]
    out = subprocess.run(cmd, capture_output=True, text=True, encoding="utf-8", errors="replace")
    if out.returncode != 0:
        raise RuntimeError(f"ffprobe 失败：{out.stderr.strip()[:500]}")
    data = json.loads(out.stdout or "{}")
    streams = data.get("streams") or []
    if not streams:
        raise RuntimeError("文件里没有视频流")
    stream = streams[0]
    duration = stream.get("duration") or (data.get("format") or {}).get("duration")
    fps_text = str(stream.get("r_frame_rate") or "0/1")
    try:
        num, den = fps_text.split("/")
        fps = float(num) / float(den) if float(den) else 0.0
    except Exception:
        fps = 0.0
    return {
        "width": int(stream.get("width") or 0),
        "height": int(stream.get("height") or 0),
        "duration_s": float(duration) if duration is not None else None,
        "fps": fps,
        "nb_frames": int(stream["nb_frames"]) if str(stream.get("nb_frames", "")).isdigit() else None,
    }


def read_gray_frames(
    video: Path, width: int, height: int, fps: float
) -> Tuple[List[bytes], int, int]:
    ffmpeg = find_binary("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("找不到 ffmpeg：请安装 ffmpeg 或设置 MARGUERITE_FFMPEG")
    cmd = [
        ffmpeg,
        "-v",
        "error",
        "-i",
        str(video),
        "-vf",
        f"fps={fps:g},scale={width}:{height},format=gray",
        "-f",
        "rawvideo",
        "-pix_fmt",
        "gray",
        "-",
    ]
    proc = subprocess.run(cmd, capture_output=True)
    if proc.returncode != 0:
        err = proc.stderr.decode("utf-8", "replace").strip()
        raise RuntimeError(f"ffmpeg 解码失败：{err[:500]}")
    frame_size = width * height
    raw = proc.stdout
    count = len(raw) // frame_size
    frames = [raw[i * frame_size : (i + 1) * frame_size] for i in range(count)]
    return frames, width, height


def frame_mad(a: bytes, b: bytes, step: int = 1) -> float:
    total = 0
    n = 0
    for i in range(0, len(a), step):
        total += abs(a[i] - b[i])
        n += 1
    return total / max(1, n)


def block_changed_ratio(
    a: bytes, b: bytes, width: int, height: int, block: int = 16, threshold: float = 6.0
) -> float:
    changed = 0
    total = 0
    for by in range(0, height - block + 1, block):
        for bx in range(0, width - block + 1, block):
            s = 0
            n = 0
            for y in range(by, by + block, 2):
                base = y * width + bx
                for x in range(0, block, 2):
                    s += abs(a[base + x] - b[base + x])
                    n += 1
            total += 1
            if s / max(1, n) >= threshold:
                changed += 1
    return changed / max(1, total)


def best_shift(
    a: bytes, b: bytes, width: int, height: int, radius: int = 2
) -> Tuple[float, int, int]:
    """估计相机整体位移：返回 (残差 MAD, dx, dy)。只在 ±radius 内搜索。"""
    best = (frame_mad(a, b, step=3), 0, 0)
    for dy in range(-radius, radius + 1):
        for dx in range(-radius, radius + 1):
            if dx == 0 and dy == 0:
                continue
            y0 = max(0, dy)
            y1 = min(height, height + dy)
            x0 = max(0, dx)
            x1 = min(width, width + dx)
            if y1 <= y0 or x1 <= x0:
                continue
            total = 0
            n = 0
            for y in range(y0, y1, 3):
                src = y * width
                dst = (y - dy) * width - dx
                for x in range(x0, x1, 3):
                    total += abs(a[src + x] - b[dst + x])
                    n += 1
            mad = total / max(1, n)
            if mad < best[0]:
                best = (mad, dx, dy)
    return best


def summarize_motion(
    mads: Sequence[float],
    changed_blocks: Sequence[float],
    residuals: Sequence[float],
    shifts: Sequence[Tuple[int, int]],
    cuts: Sequence[bool],
    fps: float,
    duration_s: float,
) -> Dict[str, Any]:
    transitions = len(mads)
    if transitions == 0:
        return {
            "verdict": "fail",
            "issues": [_issue("fail", "no_frames", "没有可分析帧")],
            "metrics": {"sampled_frames": 0},
        }
    motion = [m >= 2.0 for m in mads]
    static = [m < 1.2 for m in mads]
    camera = [
        (dx != 0 or dy != 0) and res < mad * 0.75 and block > 0.5
        for mad, res, (dx, dy), block in zip(mads, residuals, shifts, changed_blocks)
    ]
    local = [
        res >= 1.5 and 0.05 <= block <= 0.8
        for res, block in zip(residuals, changed_blocks)
    ]
    longest = 0
    run = 0
    for s in static:
        run = run + 1 if s else 0
        longest = max(longest, run)
    sorted_mads = sorted(mads)
    p95 = sorted_mads[min(len(sorted_mads) - 1, int(len(sorted_mads) * 0.95))]
    metrics = {
        "sampled_frames": transitions + 1,
        "transitions": transitions,
        "sample_fps": fps,
        "duration_s": round(duration_s, 3),
        "motion_coverage": round(sum(motion) / transitions, 4),
        "static_ratio": round(sum(static) / transitions, 4),
        "camera_only_ratio": round(sum(camera) / max(1, sum(motion)), 4),
        "local_motion_ratio": round(sum(local) / max(1, transitions), 4),
        "cuts": sum(1 for c in cuts if c),
        "mean_mad": round(sum(mads) / transitions, 4),
        "p95_mad": round(p95, 4),
        "max_mad": round(max(mads), 4),
        "longest_static_s": round(longest / max(1e-6, fps), 3),
        "motion_seconds": round(sum(motion) / max(1e-6, fps), 3),
    }
    issues: List[Dict[str, Any]] = []
    if duration_s >= 3 and metrics["motion_coverage"] < 0.35:
        issues.append(
            _issue(
                "fail",
                "mostly_static",
                f"只有 {metrics['motion_coverage'] * 100:.1f}% 的相邻帧有明显变化：影片大部分时间是静态图/静止画面",
            )
        )
    if duration_s >= 4 and metrics["static_ratio"] > 0.65:
        issues.append(
            _issue(
                "fail",
                "static_dominant",
                f"{metrics['static_ratio'] * 100:.1f}% 的相邻帧几乎无变化：静态占比过高",
            )
        )
    if duration_s >= 4 and metrics["longest_static_s"] >= 2.5:
        issues.append(
            _issue(
                "fail",
                "dead_air",
                f"最长静止段 {metrics['longest_static_s']:.2f}s：超过 2.5s 的等待没有新事件",
            )
        )
    if metrics["motion_coverage"] >= 0.35 and metrics["camera_only_ratio"] > 0.75 and metrics["local_motion_ratio"] < 0.2:
        issues.append(
            _issue(
                "warn",
                "camera_only",
                "运动主要来自整体镜头位移，主体自身缺少可辨认动作：检查是否只是整张图在推拉",
            )
        )
    if duration_s > 4 and metrics["cuts"] > max(4, duration_s * 1.5):
        issues.append(
            _issue(
                "warn",
                "overcut",
                f"检测到 {metrics['cuts']} 次强切：确认每次切换都有信息职责，而不是碎剪掩盖空转",
            )
        )
    if metrics["mean_mad"] < 3.0 and duration_s >= 3:
        issues.append(
            _issue("warn", "low_energy", "整体帧间变化偏低：检查动作幅度/主体尺度是否足以被看见")
        )
    issues.append(
        _issue(
            "info",
            "readability_not_measured",
            "本工具只测量运动，不判断文字可读性、品牌准确性与声音质量；这些必须人工看片/审听",
        )
    )
    fails = sum(1 for i in issues if i["severity"] == "fail")
    warns = sum(1 for i in issues if i["severity"] == "warn")
    return {
        "verdict": "fail" if fails else ("warn" if warns else "pass"),
        "issues": issues,
        "metrics": metrics,
        "series": {
            "mad": [round(m, 3) for m in mads],
            "changed_blocks": [round(c, 3) for c in changed_blocks],
            "residual": [round(r, 3) for r in residuals],
            "shift": [{"dx": dx, "dy": dy} for dx, dy in shifts],
            "cut": list(cuts),
        },
    }


def audit_video(video: Path, fps: float = 6.0, width: int = 160) -> Dict[str, Any]:
    if not video.exists():
        raise RuntimeError(f"视频不存在：{video}")
    info = probe_video(video)
    if info["width"] <= 0 or info["height"] <= 0:
        raise RuntimeError("无法读取视频尺寸")
    height = max(2, int(round(info["height"] * width / info["width"] / 2)) * 2)
    frames, width, height = read_gray_frames(video, width, height, fps)
    if len(frames) < 2:
        raise RuntimeError("有效帧少于 2，无法判断运动")
    mads: List[float] = []
    blocks: List[float] = []
    residuals: List[float] = []
    shifts: List[Tuple[int, int]] = []
    cuts: List[bool] = []
    for a, b in zip(frames, frames[1:]):
        mad = frame_mad(a, b)
        block = block_changed_ratio(a, b, width, height)
        res, dx, dy = best_shift(a, b, width, height)
        mads.append(mad)
        blocks.append(block)
        residuals.append(res)
        shifts.append((dx, dy))
        cuts.append(mad > 30 and block > 0.65)
    duration = info.get("duration_s") or (len(frames) / max(1e-6, fps))
    summary = summarize_motion(mads, blocks, residuals, shifts, cuts, fps, duration)
    summary["input"] = {
        "path": str(video.resolve()),
        "width": info["width"],
        "height": info["height"],
        "duration_s": info.get("duration_s"),
        "fps": info.get("fps"),
        "sample_fps": fps,
        "analysis_size": f"{width}x{height}",
    }
    summary["review_checklist"] = [
        "实际播放：关键动作是否有起势、变化、落点，而不是只看抽帧？",
        "主体是否自己发生可辨认变化，而不只是整张画面在推拉？",
        "动作结束后的时间是否还有新事件，还是进入空转？",
        "文字在运动期间是否清楚，落点是否保留可读状态？",
        "声音是否锚定接触、到位、语义替换等真实感知事件？",
    ]
    return summary


# ───────────────────────────── CLI ─────────────────────────────


def cmd_compile(args: argparse.Namespace) -> int:
    raw = _read_json(Path(args.brief))
    if not isinstance(raw, dict):
        raise RuntimeError("brief 顶层必须是 JSON 对象")
    result = compile_brief(raw)
    _write_json(Path(args.out) if args.out else None, result)
    return 0 if result["verdict"] in {"pass", "warn"} else 2


def cmd_audit(args: argparse.Namespace) -> int:
    result = audit_video(Path(args.video), fps=args.fps, width=args.width)
    _write_json(Path(args.out) if args.out else None, result)
    return 0 if result["verdict"] in {"pass", "warn"} else 2


def _run_ffmpeg(args: Sequence[str]) -> None:
    ffmpeg = find_binary("ffmpeg")
    if not ffmpeg:
        raise RuntimeError("找不到 ffmpeg")
    proc = subprocess.run([ffmpeg, "-y", *args], capture_output=True, text=True)
    if proc.returncode != 0:
        raise RuntimeError(proc.stderr[-800:])


def cmd_selftest(_args: argparse.Namespace) -> int:
    with tempfile.TemporaryDirectory(prefix="openmotion-selftest-") as tmp:
        tmp_path = Path(tmp)
        static = tmp_path / "static.mp4"
        motion = tmp_path / "motion.mp4"
        _run_ffmpeg(
            [
                "-f",
                "lavfi",
                "-i",
                "color=c=gray:s=320x180:d=3:r=24",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                str(static),
            ]
        )
        _run_ffmpeg(
            [
                "-f",
                "lavfi",
                "-i",
                "testsrc2=s=320x180:d=3:r=24",
                "-c:v",
                "libx264",
                "-pix_fmt",
                "yuv420p",
                str(motion),
            ]
        )
        a = audit_video(static, fps=6, width=120)
        b = audit_video(motion, fps=6, width=120)
        ok = a["verdict"] == "fail" and b["verdict"] != "fail"
        print(
            json.dumps(
                {
                    "ok": ok,
                    "static": {"verdict": a["verdict"], "metrics": a["metrics"]},
                    "motion": {"verdict": b["verdict"], "metrics": b["metrics"]},
                },
                ensure_ascii=False,
                indent=2,
            )
        )
        return 0 if ok else 2


def main(argv: Optional[Sequence[str]] = None) -> int:
    _utf8_stdio()
    parser = argparse.ArgumentParser(description="OpenMotion 适配器：动作脚本编译 + 实际视频运动审片")
    sub = parser.add_subparsers(dest="command", required=True)

    p_compile = sub.add_parser("compile", help="把创作简报编译成动作脚本与视频提示词")
    p_compile.add_argument("brief")
    p_compile.add_argument("--out")
    p_compile.set_defaults(func=cmd_compile)

    p_audit = sub.add_parser("audit", help="审实际视频是否真的在动")
    p_audit.add_argument("video")
    p_audit.add_argument("--out")
    p_audit.add_argument("--fps", type=float, default=6.0)
    p_audit.add_argument("--width", type=int, default=160)
    p_audit.set_defaults(func=cmd_audit)

    p_self = sub.add_parser("selftest", help="用合成素材自检审片器")
    p_self.set_defaults(func=cmd_selftest)

    args = parser.parse_args(argv)
    try:
        return int(args.func(args))
    except Exception as exc:  # noqa: BLE001 - CLI 边界，明确打印真实原因
        print(f"ERROR: {exc}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
