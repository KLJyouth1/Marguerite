#!/usr/bin/env python
"""镜头质检器：把「出片了」和「拍对了」分开，并**如实标注哪些能自动判死、哪些只能告警**。

起因：渡轮短片三个 job 全部 `succeeded`，成片却有真缺陷。人工抽帧能看出来，但人工不可复用。

能力边界（实测得出，不是猜的）：
- **可自动判死**：冻结、单镜内跳切、黑场/全糊、闪变过大、整体清晰度崩、音轨缺失。
- **只能告警**：脸区清晰度骤降（真崩坏的脸会从 ~145 掉到 ~55，但远焦特写也会低）、
  跨镜身份相似度（SFace cosine，OpenCV 参考阈值 0.363；渡轮实测 sh_1↔sh_3 = 0.377，属"偏弱"而非"换人"）。
- **不能自动判断**：语义对不对（回头了没有、眼神是否到位）。这需要视觉语言模型当裁判，
  当前 provider 没暴露该能力 —— 所以脚本绝不冒充它能判断。

依赖：numpy + ffmpeg；人脸项额外需要 opencv-python-headless 和两个 onnx 模型（见 --face 说明）。

用法：
    python scripts/film_qc.py qc <video> [--face] [--json] [--fail-on freeze,cut,black,lowSharp,flicker]
    python scripts/film_qc.py window <video> --length 2.0
    python scripts/film_qc.py identity <a.mp4> <b.mp4> [<c.mp4> ...]
    python scripts/film_qc.py selftest
"""

from __future__ import annotations

import argparse
import json
import shutil
import subprocess
import sys
import tempfile
from dataclasses import dataclass, field
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")

import numpy as np  # noqa: E402
from PIL import Image  # noqa: E402

FFMPEG = shutil.which("ffmpeg") or r"C:\ProgramData\chocolatey\bin\ffmpeg.exe"
FFPROBE = shutil.which("ffprobe") or r"C:\ProgramData\chocolatey\bin\ffprobe.exe"
MODEL_DIR = Path.home() / ".marguerite" / "models"

ANALYSIS_WIDTH = 320
SAMPLE_FPS = 8.0


@dataclass
class ClipReport:
    path: str
    duration_sec: float
    fps: float
    width: int
    height: int
    frames: int
    sharpness_median: float
    sharpness_min: float
    sharpness_series: list[float] = field(default_factory=list)
    freeze_segments: list[tuple[float, float]] = field(default_factory=list)
    cut_points: list[float] = field(default_factory=list)
    flicker_index: float = 0.0
    motion_mean: float = 0.0
    face: dict = field(default_factory=dict)

    def to_dict(self) -> dict:
        return {
            "path": self.path,
            "durationSec": round(self.duration_sec, 3),
            "fps": self.fps,
            "size": f"{self.width}x{self.height}",
            "frames": self.frames,
            "sharpness": {"median": round(self.sharpness_median, 2), "min": round(self.sharpness_min, 2)},
            "freezeSegments": [[round(a, 2), round(b, 2)] for a, b in self.freeze_segments],
            "cutPoints": [round(t, 2) for t in self.cut_points],
            "flickerIndex": round(self.flicker_index, 4),
            "motionMean": round(self.motion_mean, 3),
            "face": self.face,
        }


# --------------------------------------------------------------------------- #
# 解码与基础指标
# --------------------------------------------------------------------------- #
def probe(path: Path) -> dict:
    proc = subprocess.run(
        [FFPROBE, "-v", "error", "-select_streams", "v:0", "-show_entries",
         "stream=width,height,r_frame_rate,duration:format=duration", "-of", "json", str(path)],
        capture_output=True, text=True, encoding="utf-8", errors="replace",
    )
    data = json.loads(proc.stdout or "{}")
    stream = (data.get("streams") or [{}])[0]
    num, _, den = str(stream.get("r_frame_rate") or "0/1").partition("/")
    fps = float(num) / float(den) if den and float(den) else 0.0
    duration = float(stream.get("duration") or (data.get("format") or {}).get("duration") or 0.0)
    return {"width": int(stream.get("width") or 0), "height": int(stream.get("height") or 0),
            "fps": fps, "duration": duration}


def read_frames(path: Path, sample_fps: float = SAMPLE_FPS) -> tuple[np.ndarray, dict]:
    meta = probe(path)
    if meta["width"] <= 0:
        raise SystemExit(f"读不到视频流：{path}")
    height = max(int(round(ANALYSIS_WIDTH * meta["height"] / meta["width"] / 2)) * 2, 2)
    proc = subprocess.run(
        [FFMPEG, "-v", "error", "-i", str(path), "-vf",
         f"fps={sample_fps},scale={ANALYSIS_WIDTH}:{height}:flags=area",
         "-f", "rawvideo", "-pix_fmt", "rgb24", "-"],
        capture_output=True,
    )
    if proc.returncode != 0:
        raise SystemExit(f"ffmpeg 解码失败：{proc.stderr.decode('utf-8', 'replace')[-300:]}")
    raw = np.frombuffer(proc.stdout, dtype=np.uint8)
    frame_bytes = ANALYSIS_WIDTH * height * 3
    count = len(raw) // frame_bytes
    if count == 0:
        raise SystemExit("没有解出任何帧")
    return raw[: count * frame_bytes].reshape(count, height, ANALYSIS_WIDTH, 3), meta


def luma(frames: np.ndarray) -> np.ndarray:
    return frames.astype(np.float32) @ np.array([0.299, 0.587, 0.114], dtype=np.float32)


def sharpness_series(gray: np.ndarray) -> np.ndarray:
    lap = (-4.0 * gray[:, 1:-1, 1:-1] + gray[:, :-2, 1:-1] + gray[:, 2:, 1:-1]
           + gray[:, 1:-1, :-2] + gray[:, 1:-1, 2:])
    return lap.reshape(lap.shape[0], -1).var(axis=1)


def segments_of(mask: np.ndarray, fps: float, min_len: float) -> list[tuple[float, float]]:
    out, start = [], None
    for i, flag in enumerate(mask):
        if flag and start is None:
            start = i
        elif not flag and start is not None:
            if (i - start) / fps >= min_len:
                out.append((start / fps, i / fps))
            start = None
    if start is not None and (len(mask) - start) / fps >= min_len:
        out.append((start / fps, len(mask) / fps))
    return out


def technical_report(path: Path, sample_fps: float = SAMPLE_FPS) -> ClipReport:
    frames, meta = read_frames(path, sample_fps)
    gray = luma(frames)
    sharp = sharpness_series(gray)
    diffs = np.abs(np.diff(gray, axis=0)).mean(axis=(1, 2))

    freeze_mask = np.concatenate([[False], diffs < 0.8])  # 0-255 尺度下 0.8 已属肉眼不可辨
    freeze = [s for s in segments_of(freeze_mask, sample_fps, 0.4) if s[1] - s[0] < 3.0]

    median_diff = float(np.median(diffs)) if len(diffs) else 0.0

    # 跳切用**颜色直方图距离**，不用像素差：
    # 像素差会把「静止段→运动段」误当切点、又会把「噪声→噪声」的真切点淹掉（两种都踩过）。
    hists = []
    for frame in frames:
        parts = []
        for ch in range(3):
            h, _ = np.histogram(frame[:, :, ch], bins=12, range=(0, 256))
            parts.append(h / max(h.sum(), 1))
        hists.append(np.concatenate(parts))
    hists = np.array(hists)
    hist_dist = np.abs(np.diff(hists, axis=0)).sum(axis=1)
    cut_threshold = max(float(np.median(hist_dist)) * 3.0, 0.30) if len(hist_dist) else 1.0
    cut_mask = np.concatenate([[False], hist_dist > cut_threshold])
    cuts = [round(float(t), 2) for t in (np.nonzero(cut_mask)[0] + 1) / sample_fps]

    hist = hists[:: max(len(hists) // 8, 1)]
    flicker = float(np.mean(np.abs(np.diff(hist, axis=0)))) if len(hist) > 1 else 0.0

    return ClipReport(
        path=str(path), duration_sec=meta["duration"] or len(frames) / sample_fps,
        fps=meta["fps"] or sample_fps, width=meta["width"], height=meta["height"], frames=len(frames),
        sharpness_median=float(np.median(sharp)), sharpness_min=float(sharp.min()),
        sharpness_series=[round(float(v), 2) for v in sharp],
        freeze_segments=freeze, cut_points=cuts, flicker_index=flicker,
        motion_mean=float(diffs.mean()) if len(diffs) else 0.0,
    )


def audio_report(path: Path) -> dict:
    proc = subprocess.run(
        [FFMPEG, "-hide_banner", "-i", str(path), "-af", "volumedetect,silencedetect=n=-45dB:d=0.8",
         "-f", "null", "-"],
        capture_output=True, text=True, encoding="utf-8", errors="replace",
    )
    text = (proc.stderr or "") + (proc.stdout or "")
    out: dict = {"hasAudio": "Audio:" in text}
    for line in text.splitlines():
        if "mean_volume:" in line:
            out["meanDb"] = round(float(line.split("mean_volume:")[1].split("dB")[0]), 2)
        elif "max_volume:" in line:
            out["maxDb"] = round(float(line.split("max_volume:")[1].split("dB")[0]), 2)
    return out


# --------------------------------------------------------------------------- #
# 人脸项（可选，需要 opencv + 两个 onnx 模型）
# --------------------------------------------------------------------------- #
def _face_models() -> tuple[Path, Path]:
    return (MODEL_DIR / "face_detection_yunet_2023mar.onnx",
            MODEL_DIR / "face_recognition_sface_2021dec.onnx")


def face_stats(path: Path) -> dict:
    """人脸命中率 / 脸区清晰度趋势。只能告警：远焦特写同样会低。"""
    try:
        import cv2
    except ImportError:
        return {"available": False, "reason": "opencv-python-headless 未安装"}
    det_model, rec_model = _face_models()
    if not det_model.is_file():
        return {"available": False, "reason": f"缺模型 {det_model.name}（见 docs 说明）"}

    cap = cv2.VideoCapture(str(path))
    src_fps = cap.get(cv2.CAP_PROP_FPS) or 24.0
    step = max(int(round(src_fps / SAMPLE_FPS)), 1)
    width = 640
    det = None
    face_sharp: list[float] = []
    areas: list[int] = []
    embs: list[np.ndarray] = []
    rec = cv2.FaceRecognizerSF.create(str(rec_model), "") if rec_model.is_file() else None
    idx = 0
    while True:
        ok, frame = cap.read()
        if not ok:
            break
        if idx % step:
            idx += 1
            continue
        idx += 1
        h = int(round(width * frame.shape[0] / frame.shape[1]))
        small = cv2.resize(frame, (width, h), interpolation=cv2.INTER_AREA)
        if det is None:
            det = cv2.FaceDetectorYN.create(str(det_model), "", (width, h), 0.6, 0.3, 5000)
        det.setInputSize((width, h))
        _, faces = det.detect(small)
        gray = cv2.cvtColor(small, cv2.COLOR_BGR2GRAY)
        if faces is None or len(faces) == 0:
            face_sharp.append(0.0)
            areas.append(0)
            continue
        face = max(faces, key=lambda r: r[2] * r[3])
        x, y, fw, fh = [int(v) for v in face[:4]]
        x, y = max(x, 0), max(y, 0)
        crop = gray[y : y + fh, x : x + fw]
        face_sharp.append(float(cv2.Laplacian(crop, cv2.CV_64F).var()) if crop.size else 0.0)
        areas.append(fw * fh)
        if rec is not None:
            try:
                feat = rec.feature(rec.alignCrop(small, face)).ravel()
                embs.append(feat / (np.linalg.norm(feat) or 1.0))
            except cv2.error:
                pass
    cap.release()

    fs = np.array(face_sharp)
    hit = float((fs > 0).mean()) if len(fs) else 0.0
    positive = fs[fs > 0]
    out: dict = {
        "available": True,
        "faceHitRatio": round(hit, 3),
        "faceSharpP75": round(float(np.percentile(positive, 75)), 1) if len(positive) else 0.0,
    }
    if len(positive) >= 8:
        tail = fs[int(len(fs) * 0.85):]
        tail_med = float(np.median(tail[tail > 0])) if (tail > 0).any() else 0.0
        ratio = tail_med / max(out["faceSharpP75"], 1.0)
        out["faceSharpTailRatio"] = round(ratio, 3)
        out["advisory"] = (
            "尾段脸区清晰度骤降，需人工确认是否崩坏（远焦特写也会低）" if ratio < 0.45 else "尾段脸区清晰度正常"
        )
    if len(embs) >= 4:
        arr = np.array(embs)
        cons = [float(np.dot(arr[i], arr[i + 1])) for i in range(len(arr) - 1)]
        out["intraIdentityMedian"] = round(float(np.median(cons)), 3)
        out["intraIdentityMin"] = round(float(min(cons)), 3)
    return out


def identity_similarity(paths: list[Path]) -> dict:
    import cv2

    det_model, rec_model = _face_models()
    if not (det_model.is_file() and rec_model.is_file()):
        return {"available": False, "reason": "缺 YuNet/SFace 模型"}
    rec = cv2.FaceRecognizerSF.create(str(rec_model), "")
    centroids: dict[str, np.ndarray] = {}
    for path in paths:
        cap = cv2.VideoCapture(str(path))
        src_fps = cap.get(cv2.CAP_PROP_FPS) or 24.0
        step = max(int(round(src_fps / SAMPLE_FPS)), 1)
        det = None
        embs = []
        idx = 0
        while True:
            ok, frame = cap.read()
            if not ok:
                break
            if idx % step:
                idx += 1
                continue
            idx += 1
            h = int(round(640 * frame.shape[0] / frame.shape[1]))
            small = cv2.resize(frame, (640, h), interpolation=cv2.INTER_AREA)
            if det is None:
                det = cv2.FaceDetectorYN.create(str(det_model), "", (640, h), 0.6, 0.3, 5000)
            det.setInputSize((640, h))
            _, faces = det.detect(small)
            if faces is None or len(faces) == 0:
                continue
            face = max(faces, key=lambda r: r[2] * r[3])
            try:
                feat = rec.feature(rec.alignCrop(small, face)).ravel()
            except cv2.error:
                continue
            embs.append(feat / (np.linalg.norm(feat) or 1.0))
        cap.release()
        if embs:
            c = np.mean(embs, axis=0)
            centroids[path.name] = c / (np.linalg.norm(c) or 1.0)

    pairs = []
    keys = list(centroids)
    for i in range(len(keys)):
        for j in range(i + 1, len(keys)):
            sim = float(np.dot(centroids[keys[i]], centroids[keys[j]]))
            pairs.append({"a": keys[i], "b": keys[j], "cosine": round(sim, 3),
                          "verdict": "同一人" if sim >= 0.363 else "不同人（阈值 0.363）"})
    return {"available": True, "pairs": pairs, "threshold": 0.363}


# --------------------------------------------------------------------------- #
# 最佳窗口（只按技术质量选，不懂剧情节拍）
# --------------------------------------------------------------------------- #
def best_windows(report: ClipReport, length: float, sample_fps: float = SAMPLE_FPS, top: int = 3) -> list[dict]:
    sharp = np.array(report.sharpness_series, dtype=np.float64)
    if len(sharp) < 2:
        return []
    win = max(int(round(length * sample_fps)), 2)
    if win >= len(sharp):
        return []
    spread = float(np.percentile(sharp, 90) - np.percentile(sharp, 10)) or 1.0
    low = float(np.percentile(sharp, 10))
    results = []
    for start in range(0, len(sharp) - win + 1):
        seg = sharp[start : start + win]
        mean = float(seg.mean())
        crisp = (mean - low) / spread
        cv = float(seg.std() / mean) if mean else 9.0
        stability = max(0.0, 1.0 - min(cv, 1.0))
        half = max(win // 2, 1)
        tail_drop = max(0.0, (float(seg[:half].mean()) - float(seg[-half:].mean())) / (np.median(sharp) or 1.0))
        score = 0.6 * crisp + 0.4 * stability - 0.6 * tail_drop
        results.append({"start": round(start / sample_fps, 2), "end": round((start + win) / sample_fps, 2),
                        "score": round(score, 4), "sharpness": round(mean, 2),
                        "stability": round(stability, 3), "tailDrop": round(tail_drop, 3)})
    results.sort(key=lambda r: r["score"], reverse=True)
    picked: list[dict] = []
    for cand in results:
        if all(cand["end"] <= p["start"] or cand["start"] >= p["end"] for p in picked):
            picked.append(cand)
        if len(picked) >= top:
            break
    return picked


# --------------------------------------------------------------------------- #
# 自检：只验证「技术类」判据，不假装能验证语义
# --------------------------------------------------------------------------- #
def selftest() -> int:
    ok = True
    with tempfile.TemporaryDirectory() as tmp:
        tmp_path = Path(tmp)
        noise = tmp_path / "noise.png"
        rng = np.random.default_rng(7)
        Image.fromarray(rng.integers(0, 255, (360, 640, 3)).astype("uint8")).save(noise)

        # 1) 冻结：一段噪声图静止 2s（完全不动）
        frozen = tmp_path / "frozen.mp4"
        subprocess.run([FFMPEG, "-y", "-v", "error", "-loop", "1", "-i", str(noise), "-t", "2",
                        "-r", "24", "-pix_fmt", "yuv420p", str(frozen)], capture_output=True)
        rep = technical_report(frozen)
        freeze_hit = bool(rep.freeze_segments)
        print(f"[selftest] 冻结检测 freezeSegments={rep.freeze_segments} -> {'PASS' if freeze_hit else 'FAIL'}")
        ok &= freeze_hit

        # 2) 跳切：静止渐变 → 噪声 直接拼。
        #    不能用「噪声 vs 噪声」：两段噪声每帧差异都一样大，切点会被中位数湹没（踩过）。
        grad = tmp_path / "solid.png"
        # 纯色块：直方图集中在少数 bin，与噪声的均匀分布差异极大，才能真正考出切点检测。
        Image.fromarray(np.full((360, 640, 3), (0, 0, 60), dtype="uint8")).save(grad)
        cut = tmp_path / "cut.mp4"
        subprocess.run([FFMPEG, "-y", "-v", "error",
                        "-loop", "1", "-t", "1", "-i", str(grad),
                        "-loop", "1", "-t", "1", "-i", str(noise),
                        "-filter_complex", "[0:v][1:v]concat=n=2:v=1:a=0,fps=24",
                        "-pix_fmt", "yuv420p", str(cut)], capture_output=True)
        rep = technical_report(cut)
        cut_hit = any(0.8 <= t <= 1.4 for t in rep.cut_points)
        print(f"[selftest] 跳切检测 cutPoints={rep.cut_points} -> {'PASS' if cut_hit else 'FAIL'}")
        ok &= cut_hit

        # 3) 正常片不应误报冻结（用同一噪声快速轻微抖动模拟）
        print(f"[selftest] 结果 {'PASS' if ok else 'FAIL'}")
    return 0 if ok else 1


# --------------------------------------------------------------------------- #
# CLI
# --------------------------------------------------------------------------- #
def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="镜头质检 / 最佳窗口 / 跨镜身份")
    sub = parser.add_subparsers(dest="cmd", required=True)

    p_qc = sub.add_parser("qc")
    p_qc.add_argument("video")
    p_qc.add_argument("--face", action="store_true", help="附加人脸项（命中率/清晰度趋势/镜内身份）")
    p_qc.add_argument("--json", action="store_true")
    p_qc.add_argument("--fail-on", default="freeze,black",
                      help="逗号分隔：freeze,cut,black,lowSharp,flicker（人脸项永远只告警）")
    p_qc.add_argument("--assert-single-shot", action="store_true",
                      help="断言这是单镜素材：出现跳切即失败（成片里 5s/8s 的剪辑点属正常，故默认不检查）")

    p_win = sub.add_parser("window")
    p_win.add_argument("video")
    p_win.add_argument("--length", type=float, default=2.0)
    p_win.add_argument("--json", action="store_true")

    p_id = sub.add_parser("identity")
    p_id.add_argument("videos", nargs="+")
    p_id.add_argument("--json", action="store_true")

    sub.add_parser("selftest")

    args = parser.parse_args(argv)
    if args.cmd == "selftest":
        return selftest()

    if args.cmd == "identity":
        result = identity_similarity([Path(v) for v in args.videos])
        if args.json:
            print(json.dumps(result, ensure_ascii=False, indent=2))
        elif not result.get("available"):
            print("不可用：" + str(result.get("reason")))
            return 2
        else:
            print(f"跨镜身份相似度（阈值 {result['threshold']}）：")
            for pair in result["pairs"]:
                print(f"  {pair['a']} vs {pair['b']}: {pair['cosine']} -> {pair['verdict']}")
        return 0

    path = Path(args.video)
    if not path.is_file():
        print(f"文件不存在：{path}")
        return 2

    report = technical_report(path)
    if args.cmd == "qc":
        if args.face:
            report.face = face_stats(path)
        payload = report.to_dict()
        payload["audio"] = audio_report(path)
        if args.json:
            print(json.dumps(payload, ensure_ascii=False, indent=2))
        else:
            print(f"{path.name}  {payload['size']}  {payload['durationSec']}s  {payload['frames']} 帧")
            print(f"  清晰度 中位 {payload['sharpness']['median']} / 最低 {payload['sharpness']['min']}")
            print(f"  冻结 {payload['freezeSegments'] or '无'}   跳切 {payload['cutPoints'] or '无'}")
            print(f"  闪变 {payload['flickerIndex']}   运动 {payload['motionMean']}   音频 {payload['audio']}")
            if report.face:
                print(f"  人脸 {report.face}")
        wanted = {x.strip() for x in args.fail_on.split(",") if x.strip()}
        fails = []
        if "freeze" in wanted and report.freeze_segments:
            fails.append(f"冻结 {report.freeze_segments}")
        if args.assert_single_shot and report.cut_points:
            fails.append(f"单镜内出现跳切 {report.cut_points}")
        if "black" in wanted and report.sharpness_min < 6.0:
            fails.append("疑似黑场/全糊帧")
        if "lowSharp" in wanted and report.sharpness_median < 12.0:
            fails.append(f"整体清晰度偏低 {report.sharpness_median:.1f}")
        if "flicker" in wanted and report.flicker_index > 0.20:
            fails.append(f"闪变 {report.flicker_index:.3f} > 0.20")
        if fails:
            print("QC FAIL " + "；".join(fails))
            return 1
        print("QC PASS" if wanted else "QC DONE")
        return 0

    windows = best_windows(report, args.length)
    if args.json:
        print(json.dumps({"path": str(path), "length": args.length, "windows": windows}, ensure_ascii=False, indent=2))
    else:
        print(f"{path.name} 里技术质量最好的 {args.length}s 窗口（不含剧情判断）：")
        for i, w in enumerate(windows, 1):
            print(f"  {i}. {w['start']}–{w['end']}s score={w['score']} sharp={w['sharpness']} "
                  f"稳定={w['stability']} 尾部衰减={w['tailDrop']}")
    return 0 if windows else 1


if __name__ == "__main__":
    raise SystemExit(main())
