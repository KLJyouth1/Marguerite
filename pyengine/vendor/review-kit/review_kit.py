#!/usr/bin/env python3
"""review-kit — 生成式视频的审片量具（ffprobe 实测 + 抽帧 + 刚性背景位移 + 崩坏检查 + 逐条对账）。

用法:
  python review-kit/review_kit.py run --video clip.mp4 --spec specs/muse_ferry_10s/muse_ferry_10s.spec.json --out out/clip01
  python review-kit/review_kit.py probe --video clip.mp4 --out out/probe
  python review-kit/review_kit.py frames --video clip.mp4 --out out/frames --fps 2

约定:
  - 分辨率/帧数/时长/码率/音频一律以 ffprobe 实测为准，不采信接口返回。
  - 机位位移只在有刚性背景时可信；每段的 rigid_region 从 spec 读取。
  - 手指数量、头发穿模、字幕水印没有可靠自动检测器，报告里明确标 UNVERIFIED 并给证据帧。
"""
from __future__ import annotations

import argparse
import csv
import json
import math
import os
import re
import shutil
import subprocess
import sys
import tempfile
from datetime import datetime
from fractions import Fraction
from pathlib import Path

import numpy as np

try:
    import cv2
except Exception as exc:  # pragma: no cover
    print(f"[FATAL] 需要 opencv-python: {exc}", file=sys.stderr)
    raise

KIT_VERSION = "review-kit/1.0"
KIT_DIR = Path(__file__).resolve().parent
DEFAULT_MODEL_DIR = KIT_DIR / "models"
FACE_MODEL = "face_landmarker.task"
HAND_MODEL = "hand_landmarker.task"

STATUS_PASS = "PASS"
STATUS_FAIL = "FAIL"
STATUS_REPORT = "REPORT"
STATUS_MANUAL = "MANUAL"
STATUS_UNVERIFIED = "UNVERIFIED"


# ----------------------------------------------------------------------------
# 基础工具
# ----------------------------------------------------------------------------
def _run(cmd: list[str]) -> subprocess.CompletedProcess:
    return subprocess.run(cmd, stdout=subprocess.PIPE, stderr=subprocess.PIPE,
                          text=True, encoding="utf-8", errors="replace")


def _which(name: str) -> bool:
    return shutil.which(name) is not None


def _jsonable(v):
    if isinstance(v, (np.floating,)):
        return float(v)
    if isinstance(v, (np.integer,)):
        return int(v)
    if isinstance(v, np.ndarray):
        return v.tolist()
    if isinstance(v, float) and (math.isnan(v) or math.isinf(v)):
        return None
    return v


def _pct(values, q):
    vals = [float(v) for v in values if v is not None and not (isinstance(v, float) and math.isnan(v))]
    if not vals:
        return None
    return float(np.percentile(vals, q))


def _max(values):
    vals = [v for v in values if v is not None]
    return float(max(vals)) if vals else None


def _median(values):
    vals = [float(v) for v in values if v is not None]
    return float(np.median(vals)) if vals else None


def _aspect(w: int, h: int) -> str:
    g = math.gcd(w, h)
    return f"{w // g}:{h // g}"


# ----------------------------------------------------------------------------
# ffprobe / ffmpeg
# ----------------------------------------------------------------------------
def probe_video(path: str | Path) -> dict:
    path = str(path)
    if not _which("ffprobe"):
        raise RuntimeError("找不到 ffprobe，请先安装 FFmpeg 并加入 PATH")
    args = ["ffprobe", "-v", "error", "-print_format", "json",
            "-show_format", "-show_streams", "-count_frames", path]
    cp = _run(args)
    if cp.returncode != 0:
        raise RuntimeError(f"ffprobe 失败: {cp.stderr.strip()}")
    data = json.loads(cp.stdout)
    streams = data.get("streams", [])
    v = next((s for s in streams if s.get("codec_type") == "video"), None)
    if not v:
        raise RuntimeError("没有视频流")
    a = [s for s in streams if s.get("codec_type") == "audio"]
    fmt = data.get("format", {})

    def _f(x, default=None):
        try:
            return float(Fraction(str(x)))
        except Exception:
            try:
                return float(x)
            except Exception:
                return default

    fps = _f(v.get("avg_frame_rate")) or _f(v.get("r_frame_rate")) or 0.0
    duration = _f(fmt.get("duration")) or _f(v.get("duration")) or 0.0
    frames = (v.get("nb_read_frames") or v.get("nb_frames"))
    try:
        frames = int(frames)
    except Exception:
        frames = int(round(duration * fps)) if fps else None

    width, height = int(v.get("width") or 0), int(v.get("height") or 0)
    return {
        "path": str(Path(path).resolve()),
        "file_size_bytes": int(fmt.get("size") or 0),
        "format_name": fmt.get("format_name"),
        "duration_s": round(duration, 4),
        "bitrate_bps": int(fmt.get("bit_rate") or 0),
        "video": {
            "codec": v.get("codec_name"),
            "profile": v.get("profile"),
            "level": v.get("level"),
            "width": width,
            "height": height,
            "aspect": _aspect(width, height) if width and height else None,
            "fps": round(fps, 4),
            "frame_count": frames,
            "bitrate_bps": int(v.get("bit_rate") or 0),
            "pix_fmt": v.get("pix_fmt"),
            "has_b_frames": v.get("has_b_frames"),
        },
        "audio": [{
            "codec": s.get("codec_name"),
            "channels": s.get("channels"),
            "sample_rate": int(s.get("sample_rate") or 0),
            "bitrate_bps": int(s.get("bit_rate") or 0),
            "duration_s": round(_f(s.get("duration"), 0.0) or 0.0, 4),
        } for s in a],
        "raw_stream_count": len(streams),
    }


def extract_frame(video: str | Path, t: float, out: str | Path) -> str:
    out = str(out)
    Path(out).parent.mkdir(parents=True, exist_ok=True)
    cp = _run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-i", str(video),
               "-ss", f"{max(0.0, t):.3f}", "-frames:v", "1", "-q:v", "2", "-y", out])
    if cp.returncode != 0 or not Path(out).exists():
        raise RuntimeError(f"抽帧失败 t={t}: {cp.stderr.strip()}")
    return out


def make_contact_sheet(video: str | Path, duration_s: float, out: str | Path,
                       fps: float = 2.0, cols: int = 5, thumb_w: int = 320) -> dict:
    out = Path(out)
    out.parent.mkdir(parents=True, exist_ok=True)
    tmp = Path(tempfile.mkdtemp(prefix="rk_sheet_"))
    try:
        cp = _run(["ffmpeg", "-hide_banner", "-loglevel", "error", "-i", str(video),
                   "-vf", f"fps={fps},scale={thumb_w}:-1", "-q:v", "3", "-y", str(tmp / "%04d.jpg")])
        if cp.returncode != 0:
            raise RuntimeError(f"联系表抽帧失败: {cp.stderr.strip()}")
        files = sorted(tmp.glob("*.jpg"))
        if not files:
            raise RuntimeError("联系表没有抽到帧")
        tiles = [cv2.imread(str(f)) for f in files]
        tiles = [t for t in tiles if t is not None]
        th, tw = tiles[0].shape[:2]
        rows = math.ceil(len(tiles) / cols)
        sheet = np.full((rows * (th + 22), cols * tw, 3), 245, np.uint8)
        for i, img in enumerate(tiles):
            r, c = divmod(i, cols)
            y, x = r * (th + 22), c * tw
            sheet[y:y + th, x:x + tw] = img
            label = f"{i / fps:.1f}s"
            cv2.putText(sheet, label, (x + 6, y + th + 16),
                        cv2.FONT_HERSHEY_SIMPLEX, 0.45, (30, 30, 30), 1, cv2.LINE_AA)
        cv2.imwrite(str(out), sheet)
        return {"path": str(out), "frames": len(tiles), "cols": cols,
                "rows": rows, "fps": fps, "thumb_w": tw}
    finally:
        shutil.rmtree(tmp, ignore_errors=True)


# ----------------------------------------------------------------------------
# MediaPipe 封装（缺失时降级，不假装检测）
# ----------------------------------------------------------------------------
class FaceAnalyzer:
    def __init__(self, model_dir: Path):
        self.kind = "unavailable"
        self._mp = None
        self._face = None
        self._hand = None
        face_path = model_dir / FACE_MODEL
        hand_path = model_dir / HAND_MODEL
        try:
            import mediapipe as mp
            from mediapipe.tasks import python as mpp
            from mediapipe.tasks.python import vision
            self._mp = mp
            if face_path.exists():
                opts = vision.FaceLandmarkerOptions(
                    base_options=mpp.BaseOptions(model_asset_path=str(face_path)),
                    running_mode=vision.RunningMode.VIDEO,
                    num_faces=1,
                    output_face_blendshapes=True,
                    output_facial_transformation_matrixes=True,
                    min_face_detection_confidence=0.35,
                    min_face_presence_confidence=0.35,
                    min_tracking_confidence=0.35,
                )
                self._face = vision.FaceLandmarker.create_from_options(opts)
                self.kind = "mediapipe_face_landmarker"
            if hand_path.exists():
                hopt = vision.HandLandmarkerOptions(
                    base_options=mpp.BaseOptions(model_asset_path=str(hand_path)),
                    running_mode=vision.RunningMode.VIDEO,
                    num_hands=2,
                    min_hand_detection_confidence=0.35,
                    min_hand_presence_confidence=0.35,
                    min_tracking_confidence=0.35,
                )
                self._hand = vision.HandLandmarker.create_from_options(hopt)
        except Exception as exc:
            print(f"[WARN] MediaPipe 不可用，降级为 Haar/无色相分析: {exc}", file=sys.stderr)
            self._face = None
            self._hand = None
        self._haar = None
        if self._face is None:
            try:
                self._haar = cv2.CascadeClassifier(
                    cv2.data.haarcascades + "haarcascade_frontalface_default.xml")
                if not self._haar.empty():
                    self.kind = "haar_fallback"
            except Exception:
                self._haar = None

    def detect_face(self, bgr, t_ms: int, gray):
        """返回 dict 或 None。字段为归一化值。"""
        if self._face is not None and self._mp is not None:
            rgb = np.ascontiguousarray(cv2.cvtColor(bgr, cv2.COLOR_BGR2RGB))
            img = self._mp.Image(image_format=self._mp.ImageFormat.SRGB, data=rgb)
            res = self._face.detect_for_video(img, t_ms)
            if not res.face_landmarks:
                return None
            lms = res.face_landmarks[0]
            xs = [float(p.x) for p in lms]
            ys = [float(p.y) for p in lms]
            x0, x1 = max(0.0, min(xs)), min(1.0, max(xs))
            y0, y1 = max(0.0, min(ys)), min(1.0, max(ys))
            bs = {}
            if res.face_blendshapes:
                bs = {c.category_name: float(c.score) for c in res.face_blendshapes[0]}
            # 头部朝向的启发式：鼻尖相对双眼中点的水平偏移 / 眼距
            def pt(i):
                p = lms[i]
                return float(p.x), float(p.y)
            ex1, _ = pt(33)
            ex2, _ = pt(263)
            nx, _ = pt(1)
            eye_mid = (ex1 + ex2) / 2.0
            eye_dist = abs(ex2 - ex1)
            turn_index = abs(nx - eye_mid) / max(eye_dist, 1e-6)
            yaw_deg = min(90.0, turn_index * 55.0)
            gaze_offset = None
            if len(lms) >= 478 and eye_dist > 1e-6:
                def iris_center(a, b):
                    pts = lms[a:b]
                    return sum(float(p.x) for p in pts) / len(pts)

                ri = iris_center(468, 473)
                li = iris_center(473, 478)
                # 每只眼单独取内外眼角中点；用共享中点会把正视算成偏视
                r_inner, r_outer = float(lms[133].x), float(lms[33].x)
                l_inner, l_outer = float(lms[362].x), float(lms[263].x)
                r_mid, l_mid = (r_inner + r_outer) / 2.0, (l_inner + l_outer) / 2.0
                r_half = max(abs(r_outer - r_inner) / 2.0, 1e-6)
                l_half = max(abs(l_outer - l_inner) / 2.0, 1e-6)
                offs = [abs(ri - r_mid) / r_half, abs(li - l_mid) / l_half]
                gaze_offset = float(sum(offs) / 2.0)
            return {
                "x0": x0, "y0": y0, "x1": x1, "y1": y1,
                "cx": (x0 + x1) / 2.0, "cy": (y0 + y1) / 2.0,
                "w": max(0.0, x1 - x0), "h": max(0.0, y1 - y0),
                "blendshapes": bs,
                "yaw_deg": yaw_deg,
                "turn_index": turn_index,
                "gaze_offset": gaze_offset,
            }
        if self._haar is not None:
            faces = self._haar.detectMultiScale(gray, scaleFactor=1.1, minNeighbors=5,
                                               minSize=(40, 40))
            if len(faces) == 0:
                return None
            x, y, w, h = max(faces, key=lambda r: r[2] * r[3])
            H, W = gray.shape[:2]
            return {
                "x0": x / W, "y0": y / H, "x1": (x + w) / W, "y1": (y + h) / H,
                "cx": (x + w / 2) / W, "cy": (y + h / 2) / H,
                "w": w / W, "h": h / H,
                "blendshapes": {}, "yaw_deg": None, "turn_index": None,
                "gaze_offset": None,
            }
        return None

    def detect_hands(self, bgr, t_ms: int):
        if self._hand is None or self._mp is None:
            return None
        rgb = np.ascontiguousarray(cv2.cvtColor(bgr, cv2.COLOR_BGR2RGB))
        img = self._mp.Image(image_format=self._mp.ImageFormat.SRGB, data=rgb)
        res = self._hand.detect_for_video(img, t_ms)
        out = []
        for idx, lms in enumerate(res.hand_landmarks or []):
            xs = [float(p.x) for p in lms]
            ys = [float(p.y) for p in lms]
            label = None
            try:
                label = res.handedness[idx][0].category_name
            except Exception:
                pass
            out.append({
                "label": label,
                "bbox": [max(0.0, min(xs)), max(0.0, min(ys)),
                         min(1.0, max(xs)), min(1.0, max(ys))],
                "landmarks": len(lms),
            })
        return out


# ----------------------------------------------------------------------------
# 逐帧分析
# ----------------------------------------------------------------------------
def _face_sharpness(gray, face) -> float | None:
    H, W = gray.shape[:2]
    x0 = int(face["x0"] * W)
    x1 = int(face["x1"] * W)
    y0 = int(face["y0"] * H)
    y1 = int(face["y1"] * H)
    # 取脸部中心 70%，避开头发/背景
    cx, cy = (x0 + x1) // 2, (y0 + y1) // 2
    hw, hh = max(1, int((x1 - x0) * 0.35)), max(1, int((y1 - y0) * 0.35))
    crop = gray[max(0, cy - hh):min(H, cy + hh), max(0, cx - hw):min(W, cx + hw)]
    if crop.size < 64:
        return None
    crop = cv2.resize(crop, (160, 160), interpolation=cv2.INTER_AREA)
    return float(cv2.Laplacian(crop, cv2.CV_64F).var())


def _face_luma(gray, face) -> float | None:
    H, W = gray.shape[:2]
    x0, x1 = int(face["x0"] * W), int(face["x1"] * W)
    y0, y1 = int(face["y0"] * H), int(face["y1"] * H)
    crop = gray[max(0, y0):min(H, y1), max(0, x0):min(W, x1)]
    return float(crop.mean()) if crop.size else None


def _tile_sharpness(gray, tile=64) -> list[float]:
    H, W = gray.shape[:2]
    vals = []
    for y in range(0, H - tile + 1, tile):
        for x in range(0, W - tile + 1, tile):
            t = gray[y:y + tile, x:x + tile]
            vals.append(float(cv2.Laplacian(t, cv2.CV_64F).var()))
    return vals


def _bg_tile_stats(gray, face) -> dict:
    H, W = gray.shape[:2]
    tile = 64
    face_box = None
    if face:
        face_box = (face["x0"] * W - 0.2 * face["w"] * W,
                    face["y0"] * H - 0.2 * face["h"] * H,
                    face["x1"] * W + 0.2 * face["w"] * W,
                    face["y1"] * H + 0.2 * face["h"] * H)
    vals, low = [], 0
    for y in range(0, H - tile + 1, tile):
        for x in range(0, W - tile + 1, tile):
            if face_box:
                fx0, fy0, fx1, fy1 = face_box
                if not (x + tile < fx0 or x > fx1 or y + tile < fy0 or y > fy1):
                    continue
            t = gray[y:y + tile, x:x + tile]
            v = float(cv2.Laplacian(t, cv2.CV_64F).var())
            vals.append(v)
            if v < 5.0:
                low += 1
    return {
        "bg_sharpness_p50": _pct(vals, 50),
        "bg_low_detail_ratio": (low / len(vals)) if vals else None,
    }


def _grain_sigma(gray) -> float | None:
    H, W = gray.shape[:2]
    tile = 64
    sigmas = []
    for y in range(0, H - tile + 1, tile):
        for x in range(0, W - tile + 1, tile):
            t = gray[y:y + tile, x:x + tile].astype(np.float64)
            lap = cv2.Laplacian(t, cv2.CV_64F)
            mad = np.median(np.abs(lap - np.median(lap)))
            sigmas.append(mad * 1.4826 / math.sqrt(20.0))
    return _pct(sigmas, 50)


def _color_stats(bgr) -> dict:
    hsv = cv2.cvtColor(bgr, cv2.COLOR_BGR2HSV)
    h = hsv[:, :, 0].astype(np.float32) * 2.0  # 0-360
    s = hsv[:, :, 1].astype(np.float32) / 255.0
    v = hsv[:, :, 2].astype(np.float32) / 255.0
    warm = ((h <= 40) | (h >= 330)) & (s > 0.15) & (v > 0.08)
    teal = (h >= 160) & (h <= 215) & (s > 0.08) & (v > 0.08)

    def circ_mean(mask):
        if mask.sum() == 0:
            return None
        ang = np.deg2rad(h[mask])
        return float(np.rad2deg(np.arctan2(np.sin(ang).mean(), np.cos(ang).mean())) % 360)

    shadow = (v < 0.35) & (s > 0.08)
    high = (v > 0.72) & (s > 0.08)
    sh_h = circ_mean(shadow)
    hi_h = circ_mean(high)
    hint = bool(sh_h is not None and hi_h is not None and
                160 <= sh_h <= 215 and (10 <= hi_h <= 50 or 330 <= hi_h <= 360))
    return {
        "warm_ratio": float(warm.mean()),
        "teal_ratio": float(teal.mean()),
        "shadow_hue_deg": sh_h,
        "highlight_hue_deg": hi_h,
        "teal_orange_hint": hint,
    }


def analyze_video(video: str | Path, spec: dict, model_dir: Path,
                  hand_every: int = 3) -> dict:
    video = str(video)
    p = probe_video(video)
    fps = p["video"]["fps"] or 24.0
    W, H = p["video"]["width"], p["video"]["height"]
    face_ai = FaceAnalyzer(model_dir)

    small_w = 640
    small_h = max(2, int(round(H * small_w / W)))
    cap = cv2.VideoCapture(video)
    if not cap.isOpened():
        raise RuntimeError(f"无法打开视频: {video}")

    records = []
    small_frames = []
    color_samples = []
    grain_samples = []
    dof_samples = []
    bg_low_detail_samples = []
    prev_small = None
    prev_face = None
    prev_hair_edges = None
    frame_idx = 0
    while True:
        ok, frame = cap.read()
        if not ok:
            break
        t = frame_idx / fps
        gray = cv2.cvtColor(frame, cv2.COLOR_BGR2GRAY)
        small = cv2.resize(gray, (small_w, small_h), interpolation=cv2.INTER_AREA)
        luma = float(gray.mean())
        diff = 0.0 if prev_small is None else float(cv2.absdiff(small, prev_small).mean())
        rec = {
            "t": round(t, 4),
            "luma": luma,
            "frame_diff": diff,
            "face": None,
            "face_area": None,
            "face_sharpness": None,
            "face_luma": None,
            "face_cx": None,
            "face_cy": None,
            "face_w": None,
            "face_h": None,
            "face_scale_delta": None,
            "face_luma_delta": None,
            "jaw_open": None,
            "mouth_smile": None,
            "blink": None,
            "yaw_deg": None,
            "gaze_offset": None,
            "hair_edge_delta": None,
            "hands": None,
        }
        face = face_ai.detect_face(frame, int(round(t * 1000)), gray)
        if face:
            area = (face["x1"] - face["x0"]) * (face["y1"] - face["y0"])
            sharp = _face_sharpness(gray, face)
            fl = _face_luma(gray, face)
            bl = face.get("blendshapes") or {}
            jaw = bl.get("jawOpen")
            smile = max(bl.get("mouthSmileLeft", 0.0), bl.get("mouthSmileRight", 0.0))
            blink = max(bl.get("eyeBlinkLeft", 0.0), bl.get("eyeBlinkRight", 0.0))
            rec.update({
                "face": True,
                "face_area": float(area),
                "face_sharpness": sharp,
                "face_luma": fl,
                "face_cx": float(face["cx"]),
                "face_cy": float(face["cy"]),
                "face_w": float(face["w"]),
                "face_h": float(face["h"]),
                "face_scale_delta": (abs(area - prev_face["area"]) / max(prev_face["area"], 1e-6)
                                     if prev_face else None),
                "face_luma_delta": (abs(fl - prev_face["luma"])
                                    if prev_face and fl is not None and prev_face["luma"] is not None
                                    else None),
                "jaw_open": float(jaw) if jaw is not None else None,
                "mouth_smile": float(smile),
                "blink": float(blink),
                "yaw_deg": face.get("yaw_deg"),
                "gaze_offset": face.get("gaze_offset"),
            })
            # 头发带边缘时序不稳定度（启发式，不是穿模判定）
            Hh, Ww = gray.shape[:2]
            hx0 = max(0, int(face["x0"] * Ww))
            hx1 = min(Ww, int(face["x1"] * Ww))
            hy0 = max(0, int((face["y0"] - 0.35 * face["h"]) * Hh))
            hy1 = min(Hh, int((face["y0"] + 0.2 * face["h"]) * Hh))
            band = gray[hy0:hy1, hx0:hx1]
            if band.size > 100:
                band = cv2.resize(band, (160, 64), interpolation=cv2.INTER_AREA)
                edges = cv2.Canny(band, 60, 140)
                if prev_hair_edges is not None and prev_hair_edges.shape == edges.shape:
                    rec["hair_edge_delta"] = float(np.abs(edges.astype(np.int16) -
                                                          prev_hair_edges.astype(np.int16)).mean() / 255.0)
                prev_hair_edges = edges
            else:
                prev_hair_edges = None
            if sharp is not None:
                tiles = _bg_tile_stats(gray, face)
                if tiles["bg_sharpness_p50"] is not None and sharp > 0:
                    dof_samples.append(tiles["bg_sharpness_p50"] / sharp)
            prev_face = {"area": area, "luma": fl}
        else:
            # 人脸丢失后不能拿很多帧之前的脸做尺度/曝光差分
            prev_face = None
            prev_hair_edges = None

        if frame_idx % max(1, hand_every) == 0:
            hands = face_ai.detect_hands(frame, int(round(t * 1000)))
            if hands is not None:
                rec["hands"] = hands

        if frame_idx % max(1, int(fps / 2)) == 0:
            color_samples.append(_color_stats(frame))
            bt = _bg_tile_stats(gray, face)
            if bt["bg_low_detail_ratio"] is not None:
                bg_low_detail_samples.append(bt["bg_low_detail_ratio"])
        if frame_idx % max(1, int(fps)) == 0:
            g = _grain_sigma(gray)
            if g is not None:
                grain_samples.append(g)

        records.append(rec)
        small_frames.append(small)
        prev_small = small
        frame_idx += 1
    cap.release()
    if not records:
        raise RuntimeError("视频没有可读帧")

    duration = p["duration_s"]
    # 切点 / 冻结 / 黑白帧
    diffs = np.array([r["frame_diff"] for r in records], dtype=np.float64)
    base = diffs[1:] if len(diffs) > 1 else diffs
    med = float(np.median(base))
    mad = float(np.median(np.abs(base - med))) if len(base) else 0.0
    thresh = max(8.0, med + 8.0 * mad)
    cut_frames = []
    for i in range(2, len(diffs) - 1):
        if diffs[i] > thresh and diffs[i] >= diffs[i - 1] and diffs[i] >= diffs[i + 1]:
            t = records[i]["t"]
            if not cut_frames or t - cut_frames[-1] > 0.4:
                cut_frames.append(round(t, 3))
    freeze_runs = []
    run_start = None
    for r in records:
        if r["frame_diff"] < 0.35:
            if run_start is None:
                run_start = r["t"]
        else:
            if run_start is not None and r["t"] - run_start >= 1.0:
                freeze_runs.append([round(run_start, 2), round(r["t"], 2)])
            run_start = None
    if run_start is not None and duration - run_start >= 1.0:
        freeze_runs.append([round(run_start, 2), round(duration, 2)])
    black = [r["t"] for r in records if r["luma"] < 8]
    white = [r["t"] for r in records if r["luma"] > 247]

    # 每段运动 + 统计
    windows = []
    motion = {}
    for shot in spec.get("shots", []):
        w0, w1 = float(shot["timecode"]["in_s"]), float(shot["timecode"]["out_s"])
        i0, i1 = int(round(w0 * fps)), min(len(records), int(round(w1 * fps)))
        seg = next((s for s in spec.get("acceptance_plan", {}).get("segment_checks", [])
                    if s.get("shot_id") == shot["shot_id"]), {})
        rigid = seg.get("rigid_region")
        m = motion_metrics(small_frames, i0, i1, fps, rigid, W / small_w)
        motion[shot["shot_id"]] = m
        windows.append({
            "shot_id": shot["shot_id"],
            "window": [w0, w1],
            "metrics": window_metrics(records, w0, w1, duration),
            "motion": m,
            "rigid_region": rigid,
            "rigid_region_note": seg.get("rigid_region_note"),
        })

    global_metrics = window_metrics(records, 0.0, duration if duration > 0 else 1e9, duration)
    motion_reliable = [m for m in motion.values() if m.get("reliable")]
    global_metrics["motion.jitter_rms_px"] = _median([m.get("jitter_rms_px") for m in motion_reliable]) if motion_reliable else None
    global_metrics["motion.max_step_px"] = _max([m.get("max_step_px") for m in motion_reliable]) if motion_reliable else None
    global_metrics["motion.scale_total_pct"] = _max([abs(m.get("scale_total_pct") or 0) for m in motion.values()]) if motion else None
    global_metrics["motion.class"] = motion_reliable[0].get("class") if motion_reliable else None
    global_metrics["cut_times_s"] = cut_frames
    global_metrics["cut_count"] = len(cut_frames)
    global_metrics["cut_near_all"] = cut_near_all(
        cut_frames,
        spec.get("acceptance_plan", {}).get("cut_check", {}).get("expected_cuts_s", []),
        float(spec.get("acceptance_plan", {}).get("cut_check", {}).get("tolerance_s", 0.4)),
    )
    global_metrics["grain_sigma"] = _pct(grain_samples, 50)
    global_metrics["dof_ratio"] = _pct(dof_samples, 50)
    global_metrics["bg_blob_like_ratio"] = _pct(bg_low_detail_samples, 50)
    global_metrics["freeze_runs"] = freeze_runs
    global_metrics["black_frames"] = black
    global_metrics["white_frames"] = white
    global_metrics["face_luma_delta_max"] = _max([r["face_luma_delta"] for r in records])
    global_metrics["face_scale_delta_max"] = _max([r["face_scale_delta"] for r in records])

    # 颜色
    color = {}
    for k in ("warm_ratio", "teal_ratio"):
        color[k] = _median([c[k] for c in color_samples])
    for k in ("shadow_hue_deg", "highlight_hue_deg"):
        color[k] = _median([c[k] for c in color_samples if c[k] is not None])
    color["teal_orange_hint"] = bool(any(c["teal_orange_hint"] for c in color_samples))
    global_metrics["color"] = color

    analysis = {
        "kit_version": KIT_VERSION,
        "analyzed_at": datetime.now().isoformat(timespec="seconds"),
        "_records": records,
        "probe": p,
        "face_backend": face_ai.kind,
        "records_count": len(records),
        "global": global_metrics,
        "windows": windows,
        "motion": motion,
        "cuts": cut_frames,
        "color": color,
        "freeze_runs": freeze_runs,
        "black_frames": black,
        "white_frames": white,
        "detection_limits": [
            "手指数量/多指并指：MediaPipe HandLandmarker 固定输出 21 点，无法判断 6 指；只能确认手是否入画",
            "头发穿模：无分割/网格模型，只给头发带边缘时序不稳定度，需人眼确认",
            "字幕/水印/logo：无 OCR（本机未装 tesseract），只能人工看证据帧",
            "口型：用 jawOpen/mouthSmile blendshape，低分辨率与侧脸时不可靠",
            "机位位移：只有刚性背景区域可信；ECU 无背景时标 UNVERIFIED",
        ],
    }
    return analysis


def cut_near_all(cuts: list[float], expected: list[float], tol: float) -> bool:
    if not expected:
        return True
    return all(any(abs(c - e) <= tol for c in cuts) for e in expected)


def window_metrics(records: list[dict], t0: float, t1: float, duration: float) -> dict:
    rs = [r for r in records if t0 <= r["t"] < t1]
    total = len(rs) or 1
    faces = [r for r in rs if r.get("face")]
    fcount = len(faces)
    mouth = [r["jaw_open"] for r in faces if r.get("jaw_open") is not None]
    yaw = [r["yaw_deg"] for r in faces if r.get("yaw_deg") is not None]
    gaze = [r["gaze_offset"] for r in faces if r.get("gaze_offset") is not None]
    sharp = [r["face_sharpness"] for r in faces if r.get("face_sharpness") is not None]
    center = [math.hypot(r["face_cx"] - 0.5, r["face_cy"] - 0.5)
              for r in faces if r.get("face_cx") is not None]
    area = [r["face_area"] for r in faces if r.get("face_area") is not None]
    hands = [r for r in rs if r.get("hands")]
    blink_events = 0
    prev_blink = False
    for r in faces:
        b = r.get("blink")
        if b is None:
            continue
        cur = b >= 0.5
        if cur and not prev_blink:
            blink_events += 1
        prev_blink = cur
    span = max(1e-6, min(t1, duration) - t0)
    return {
        "window": [t0, t1],
        "face_detected_ratio": round(fcount / total, 4),
        "face_area_ratio_p50": _pct([a for a in area], 50),
        "face_sharpness_p50": _pct(sharp, 50),
        "face_scale_delta_max": _max([r["face_scale_delta"] for r in faces]),
        "face_luma_delta_max": _max([r["face_luma_delta"] for r in faces]),
        "mouth_open_p95": _pct(mouth, 95),
        "mouth_open_max": _max(mouth),
        "mouth_smile_max": _max([r["mouth_smile"] for r in faces]),
        "head_yaw_abs_p50_deg": _pct(yaw, 50),
        "gaze_offset_abs_p50": _pct(gaze, 50),
        "hair_edge_instability_p95": _pct([r["hair_edge_delta"] for r in faces], 95),
        "face_center_offset_p50": _pct(center, 50),
        "blink_per_min": round(blink_events / span * 60.0, 2),
        "hand_detected_ratio": round(len(hands) / total, 4),
        "hand_count_max": max((len(r["hands"]) for r in hands), default=0),
    }


# ----------------------------------------------------------------------------
# 机位运动：刚性背景
# ----------------------------------------------------------------------------
def _inside_region(cx: float, cy: float, region) -> bool:
    x, y, w, h = region
    return x <= cx <= x + w and y <= cy <= y + h


def motion_metrics(frames: list[np.ndarray], i0: int, i1: int, fps: float,
                   rigid, scale_to_orig: float) -> dict:
    n = i1 - i0
    if n < 3:
        return {"frames": max(0, n), "reliable": False, "reason": "window too short",
                "jitter_rms_px": None, "max_step_px": None, "drift_px": None,
                "scale_total_pct": None, "rot_total_deg": None, "class": None}
    orb = cv2.ORB_create(nfeatures=1500, fastThreshold=12)
    bf = cv2.BFMatcher(cv2.NORM_HAMMING, crossCheck=True)
    txs, tys, scales, rots, inlier_ratios = [], [], [], [], []
    scale_valid = []
    tile_shifts = []
    h, w = frames[0].shape[:2]
    tile = 80
    for k in range(i0 + 1, i1):
        prev, cur = frames[k - 1], frames[k]
        # 1) 刚性背景块相位相关（主证据）
        dxs, dys, resps = [], [], []
        for yy in range(0, h - tile + 1, tile):
            for xx in range(0, w - tile + 1, tile):
                if rigid is not None:
                    cx = (xx + tile / 2) / w
                    cy = (yy + tile / 2) / h
                    if not _inside_region(cx, cy, rigid):
                        continue
                a = prev[yy:yy + tile, xx:xx + tile].astype(np.float32)
                b = cur[yy:yy + tile, xx:xx + tile].astype(np.float32)
                win = cv2.createHanningWindow((tile, tile), cv2.CV_32F)
                try:
                    (dx, dy), resp = cv2.phaseCorrelate(a, b, win)
                except Exception:
                    continue
                if resp > 0.05:
                    dxs.append(dx)
                    dys.append(dy)
                    resps.append(resp)
        if dxs:
            tx = float(np.median(dxs)) * scale_to_orig
            ty = float(np.median(dys)) * scale_to_orig
            spread = float(np.median(np.abs(np.array(dxs) - np.median(dxs)))) * scale_to_orig
            tile_shifts.append((tx, ty, spread, len(dxs)))
        else:
            tile_shifts.append((None, None, None, 0))
        # 2) ORB + RANSAC 相似变换（尺度/旋转）
        k1, d1 = orb.detectAndCompute(prev, None)
        k2, d2 = orb.detectAndCompute(cur, None)
        M = None
        if d1 is not None and d2 is not None and len(k1) >= 8 and len(k2) >= 8:
            matches = bf.match(d1, d2)
            matches = sorted(matches, key=lambda m: m.distance)[:800]
            if len(matches) >= 8:
                src = np.float32([k1[m.queryIdx].pt for m in matches])
                dst = np.float32([k2[m.trainIdx].pt for m in matches])
                if rigid is not None:
                    keep = np.array([_inside_region(x / w, y / h, rigid) for x, y in src])
                    src, dst = src[keep], dst[keep]
                if len(src) >= 8:
                    M, inliers = cv2.estimateAffinePartial2D(
                        src, dst, method=cv2.RANSAC, ransacReprojThreshold=2.5,
                        maxIters=3000, confidence=0.995, refineIters=10)
                    if M is not None and inliers is not None:
                        a, b = float(M[0, 0]), float(M[0, 1])
                        sc = math.hypot(a, b)
                        rot = math.degrees(math.atan2(b, a))
                        inlier_ratios.append(float(inliers.mean()))
                        # 单帧相似变换必须是平滑的小量；否则是误匹配，不能当推拉
                        if 0.85 <= sc <= 1.18 and abs(rot) <= 4.0 and float(inliers.mean()) >= 0.15:
                            scales.append(sc)
                            rots.append(rot)
                            scale_valid.append(True)
                        else:
                            scales.append(1.0)
                            rots.append(0.0)
                            scale_valid.append(False)
        if M is None:
            scales.append(1.0)
            rots.append(0.0)
            inlier_ratios.append(0.0)
            scale_valid.append(False)
        tx_tile, ty_tile = tile_shifts[-1][0], tile_shifts[-1][1]
        if tx_tile is None:
            tx_tile, ty_tile = 0.0, 0.0
        txs.append(tx_tile)
        tys.append(ty_tile)

    txs = np.array(txs, dtype=np.float64)
    tys = np.array(tys, dtype=np.float64)
    scales = np.array(scales, dtype=np.float64)
    rots = np.array(rots, dtype=np.float64)
    # 高频抖动：去掉 5 帧滑动平均
    if len(txs) >= 7:
        win = 5
        smooth = np.convolve(txs, np.ones(win) / win, mode="same")
        resid = txs - smooth
        jitter = float(np.sqrt(np.mean(resid[2:-2] ** 2)))
    else:
        jitter = float(np.std(np.diff(txs))) if len(txs) > 2 else None
    max_step = float(np.max(np.abs(np.diff(txs)))) if len(txs) > 1 else 0.0
    drift = float(math.hypot(txs[-1] - txs[0], tys[-1] - tys[0])) if len(txs) > 1 else 0.0
    valid_arr = np.array(scale_valid, dtype=bool)
    valid_scales = np.array(scales, dtype=np.float64)[valid_arr]
    valid_rots = np.array(rots, dtype=np.float64)[valid_arr]
    scale_valid_ratio = float(valid_arr.mean()) if len(valid_arr) else 0.0
    if len(valid_scales) >= 3:
        scale_total = float((np.prod(valid_scales) - 1.0) * 100.0)
        rot_total = float(np.sum(valid_rots))
        dscale = np.diff(valid_scales)
        mono = float(np.mean(np.sign(dscale) == np.sign(scale_total))) if abs(scale_total) > 1e-6 else 0.0
        scale_reliable = True
    else:
        scale_total = None
        rot_total = None
        mono = 0.0
        scale_reliable = False
    spreads = [s[2] for s in tile_shifts if s[2] is not None]
    if scale_reliable and abs(scale_total) >= 1.2 and mono >= 0.6:
        cls = "push_in" if scale_total > 0 else "pull_out"
    elif drift >= 12.0:
        cls = "pan_or_tilt"
    elif jitter is not None and (jitter >= 0.8 or max_step >= 4.0):
        cls = "handheld"
    else:
        cls = "static"
    return {
        "frames": n,
        "reliable": rigid is not None,
        "reason": None if rigid is not None else "no rigid background in this window",
        "jitter_rms_px": round(jitter, 3) if jitter is not None else None,
        "max_step_px": round(max_step, 3),
        "drift_px": round(drift, 3),
        "scale_total_pct": round(scale_total, 3) if scale_total is not None else None,
        "scale_reliable": scale_reliable,
        "scale_valid_ratio": round(scale_valid_ratio, 3),
        "rot_total_deg": round(rot_total, 3) if rot_total is not None else None,
        "class": cls,
        "bg_shift_spread_px_p50": round(float(np.median(spreads)), 3) if spreads else None,
        "ransac_inlier_ratio_p50": round(float(np.median(inlier_ratios)), 3) if inlier_ratios else None,
        "tile_count_p50": int(np.median([s[3] for s in tile_shifts])) if tile_shifts else 0,
    }


# ----------------------------------------------------------------------------
# 对账与报告
# ----------------------------------------------------------------------------
def _cmp(actual, op, expected):
    if actual is None:
        return STATUS_UNVERIFIED
    try:
        if op == "equals":
            return STATUS_PASS if str(actual) == str(expected) else STATUS_FAIL
        if op == "between":
            lo, hi = expected
            return STATUS_PASS if lo <= float(actual) <= hi else STATUS_FAIL
        if op == "<=":
            return STATUS_PASS if float(actual) <= float(expected) else STATUS_FAIL
        if op == ">=":
            return STATUS_PASS if float(actual) >= float(expected) else STATUS_FAIL
        if op == "min_width_height":
            m = re.match(r"(\d+)x(\d+)", str(actual))
            if not m:
                return STATUS_UNVERIFIED
            return STATUS_PASS if int(m.group(1)) >= expected[0] and int(m.group(2)) >= expected[1] else STATUS_FAIL
        if op == "report_only":
            return STATUS_REPORT
        if op == "manual":
            return STATUS_MANUAL
    except Exception:
        return STATUS_UNVERIFIED
    return STATUS_UNVERIFIED


def evaluate(spec: dict, analysis: dict) -> dict:
    p = analysis["probe"]
    g = analysis["global"]
    res = f"{p['video']['width']}x{p['video']['height']}"
    metrics = {
        "resolution": res,
        "width": p["video"]["width"],
        "height": p["video"]["height"],
        "aspect": p["video"]["aspect"],
        "fps": p["video"]["fps"],
        "duration_s": p["duration_s"],
        "frame_count": p["video"]["frame_count"],
        "bitrate_bps": p["bitrate_bps"],
        "video_bitrate_bps": p["video"]["bitrate_bps"],
        "audio.present": bool(p["audio"]),
        "audio.streams": p["audio"],
        "codec": p["video"]["codec"],
        "pix_fmt": p["video"]["pix_fmt"],
        **{k: v for k, v in g.items() if not isinstance(v, (list, dict))},
        "color.teal_orange_hint": g["color"]["teal_orange_hint"],
        "color.shadow_hue_deg": g["color"]["shadow_hue_deg"],
        "color.highlight_hue_deg": g["color"]["highlight_hue_deg"],
        "color.warm_ratio": g["color"]["warm_ratio"],
        "color.teal_ratio": g["color"]["teal_ratio"],
    }
    # 每段 window 指标
    for w in analysis["windows"]:
        wm = w["metrics"]
        wm["motion.jitter_rms_px"] = w["motion"].get("jitter_rms_px")
        wm["motion.max_step_px"] = w["motion"].get("max_step_px")
        wm["motion.drift_px"] = w["motion"].get("drift_px")
        wm["motion.scale_total_pct"] = w["motion"].get("scale_total_pct")
        wm["motion.scale_reliable"] = w["motion"].get("scale_reliable")
        wm["motion.class"] = w["motion"].get("class")
        wm["motion.reliable"] = w["motion"].get("reliable")

    checks = {"hard": [], "segments": [], "prompt": []}
    for item in spec.get("acceptance_plan", {}).get("hard_checks", []):
        metric = item["metric"]
        actual = metrics.get(metric)
        status = _cmp(actual, item["op"], item.get("value"))
        checks["hard"].append({
            "id": item["id"], "metric": metric, "actual": actual,
            "expected": item.get("value", item["op"]), "op": item["op"],
            "status": status, "note": item.get("note"),
        })

    for seg in spec.get("acceptance_plan", {}).get("segment_checks", []):
        w = next((x for x in analysis["windows"] if x["shot_id"] == seg["shot_id"]), None)
        wm = w["metrics"] if w else {}
        rows = []
        for item in seg.get("design_checks", []):
            metric = item["metric"]
            actual = wm.get(metric)
            status = _cmp(actual, item["op"], item.get("value"))
            if status == STATUS_FAIL and metric.startswith("motion.") and not wm.get("motion.reliable"):
                status = STATUS_UNVERIFIED
            if metric == "motion.scale_total_pct" and not wm.get("motion.scale_reliable"):
                status = STATUS_UNVERIFIED
            rows.append({
                "metric": metric, "actual": actual,
                "expected": item.get("value"), "op": item["op"],
                "status": status, "note": item.get("note"),
            })
        checks["segments"].append({
            "shot_id": seg["shot_id"], "window": seg["window"],
            "design_checks": rows,
            "manual_checks": seg.get("manual_checks", []),
            "motion": w["motion"] if w else None,
            "rigid_region": seg.get("rigid_region"),
        })

    for item in spec.get("acceptance_plan", {}).get("prompt_reconciliation", []):
        metric = item.get("metric") or ""
        op = item.get("op", "manual")
        actual = metrics.get(metric) if metric else None
        if op == "manual":
            status = STATUS_MANUAL
        elif item.get("manual") and op != "report_only":
            status = STATUS_MANUAL
            if op in ("<=", ">=") and actual is not None and _cmp(actual, op, item.get("value")) == STATUS_FAIL:
                status = "REVIEW"
        elif op == "report_only":
            status = STATUS_REPORT
        else:
            status = _cmp(actual, op, item.get("value"))
        if item.get("calibrated") is False and status in (STATUS_PASS, STATUS_FAIL):
            status = "HEURISTIC_PASS" if status == STATUS_PASS else "HEURISTIC_FAIL"
        checks["prompt"].append({
            "id": item["id"], "requirement": item["requirement"],
            "capability": item["capability"], "metric": metric,
            "actual": actual, "expected": item.get("value"), "op": op,
            "status": status, "calibrated": item.get("calibrated"),
            "post_fix": item.get("post_fix"),
        })

    # 结论
    hard_fail = [c for c in checks["hard"] if c["status"] == STATUS_FAIL]
    seg_fail = [c for s in checks["segments"] for c in s["design_checks"] if c["status"] == STATUS_FAIL]
    prompt_fail = [c for c in checks["prompt"]
                   if c["status"] == STATUS_FAIL and c["capability"] not in ("UNSUPPORTED", "POST_ONLY")]
    retry_fail = [c for c in prompt_fail if c["id"] in ("P09_no_mouth", "P10_three_shots")]
    manual = [c for c in checks["prompt"] if c["status"] in (STATUS_MANUAL, "REVIEW")]
    manual += [{"manual_check": m, "shot_id": s["shot_id"]}
               for s in checks["segments"] for m in s["manual_checks"]]

    if hard_fail:
        verdict = "REJECT_TECH"
        reason = "技术硬闸未过：" + "、".join(c["id"] for c in hard_fail)
    elif seg_fail or retry_fail:
        verdict = "RETRY_OR_POST"
        reason = "结构与表演项未达标：" + "、".join(
            [c["id"] for c in retry_fail] + [c["metric"] for c in seg_fail])
    else:
        verdict = "ACCEPT_WITH_POST"
        reason = "技术闸通过；已知模型边界项进后期，未验证项进人工队列"
    return {
        "metrics": metrics,
        "checks": checks,
        "manual_queue": manual,
        "verdict": {"code": verdict, "reason": reason,
                    "hard_fail": [c["id"] for c in hard_fail],
                    "segment_fail": [c["metric"] for c in seg_fail],
                    "prompt_fail": [c["id"] for c in prompt_fail],
                    "retry_blocking": [c["id"] for c in retry_fail]},
    }


def _md_table(headers: list[str], rows: list[list]) -> str:
    out = ["| " + " | ".join(str(h) for h in headers) + " |",
           "|" + "|".join(["---"] * len(headers)) + "|"]
    for r in rows:
        out.append("| " + " | ".join("" if v is None else str(v) for v in r) + " |")
    return "\n".join(out)


def write_reports(video: str | Path, spec: dict, analysis: dict, evaluation: dict,
                  out_dir: str | Path, evidence: dict, spec_path: str | Path) -> dict:
    out = Path(out_dir)
    out.mkdir(parents=True, exist_ok=True)
    p = analysis["probe"]

    # 逐帧 CSV
    csv_path = out / "frames.csv"
    with csv_path.open("w", newline="", encoding="utf-8") as f:
        wr = csv.writer(f)
        wr.writerow(["t", "luma", "frame_diff", "face", "face_area", "face_sharpness",
                     "face_cx", "face_cy", "jaw_open", "yaw_deg", "gaze_offset",
                     "hair_edge_delta", "hands", "face_scale_delta", "face_luma_delta"])
        for r in analysis.get("_records", []):
            wr.writerow([r.get(k) for k in ("t", "luma", "frame_diff", "face", "face_area",
                                            "face_sharpness", "face_cx", "face_cy", "jaw_open",
                                            "yaw_deg", "gaze_offset", "hair_edge_delta", "hands",
                                            "face_scale_delta", "face_luma_delta")])

    report = {
        "kit_version": KIT_VERSION,
        "generated_at": datetime.now().isoformat(timespec="seconds"),
        "video": str(Path(video).resolve()),
        "spec": str(Path(spec_path).resolve()),
        "spec_id": spec.get("spec_id"),
        "probe": p,
        "verdict": evaluation["verdict"],
        "checks": evaluation["checks"],
        "manual_queue": evaluation["manual_queue"],
        "metrics": evaluation["metrics"],
        "motion": analysis["motion"],
        "cuts": analysis["cuts"],
        "color": analysis["color"],
        "freeze_runs": analysis["freeze_runs"],
        "black_frames": analysis["black_frames"],
        "white_frames": analysis["white_frames"],
        "face_backend": analysis["face_backend"],
        "detection_limits": analysis["detection_limits"],
        "evidence": evidence,
    }
    (out / "report.json").write_text(json.dumps(report, ensure_ascii=False, indent=2), encoding="utf-8")

    v = evaluation["verdict"]
    hard_rows = [[c["id"], c["metric"], c["actual"], c["expected"], c["status"]]
                 for c in evaluation["checks"]["hard"]]
    seg_rows = []
    for s in evaluation["checks"]["segments"]:
        for c in s["design_checks"]:
            seg_rows.append([s["shot_id"], c["metric"], c["actual"], f'{c["op"]} {c["expected"]}', c["status"]])
    prompt_rows = [[c["id"], c["requirement"], c["capability"], c["actual"],
                    f'{c["op"]} {c["expected"]}' if c["op"] not in ("manual", "report_only") else "-",
                    c["status"], c["post_fix"] or ""]
                   for c in evaluation["checks"]["prompt"]]
    manual_rows = [[m.get("shot_id", "-"), m.get("manual_check") or m.get("id"),
                    "人工"] for m in evaluation["manual_queue"]]

    md = []
    md.append(f"# 审片报告 — {spec.get('title', '')}")
    md.append("")
    md.append(f"- 输入：`{Path(video).resolve()}`")
    md.append(f"- 规格：`{Path(spec_path).resolve()}`")
    md.append(f"- 生成时间：{report['generated_at']}")
    md.append(f"- 量具：{KIT_VERSION}（ffprobe + OpenCV + MediaPipe tasks；人脸后端 `{analysis['face_backend']}`）")
    md.append("")
    md.append("## 结论")
    md.append("")
    md.append(f"**{v['code']}** — {v['reason']}")
    md.append("")
    md.append(f"- 技术硬闸失败：{', '.join(v['hard_fail']) or '无'}")
    md.append(f"- 结构/表演失败：{', '.join(v['segment_fail']) or '无'}")
    md.append(f"- 提示词项失败：{', '.join(v['prompt_fail']) or '无'}")
    md.append(f"- 人工队列：{len(evaluation['manual_queue'])} 项（见文末）")
    md.append("")
    md.append("## ffprobe 实测")
    md.append("")
    md.append(_md_table(["项", "实测"], [
        ["分辨率", f"{p['video']['width']}×{p['video']['height']}"],
        ["画幅", p["video"]["aspect"]],
        ["帧率", f"{p['video']['fps']} fps"],
        ["帧数", p["video"]["frame_count"]],
        ["时长", f"{p['duration_s']} s"],
        ["总码率", f"{p['bitrate_bps'] / 1000:.0f} kbps"],
        ["视频码率", f"{p['video']['bitrate_bps'] / 1000:.0f} kbps"],
        ["编码", f"{p['video']['codec']} / {p['video']['pix_fmt']}"],
        ["音频", "；".join(f"{a['codec']} {a['channels']}ch {a['sample_rate']}Hz {a['bitrate_bps'] / 1000:.0f}kbps"
                          for a in p["audio"]) or "无音频流"],
    ]))
    md.append("")
    md.append("## 技术硬闸")
    md.append("")
    md.append(_md_table(["ID", "指标", "实测", "期望", "状态"], hard_rows))
    md.append("")
    md.append("## 分段时间码核对")
    md.append("")
    md.append(_md_table(["镜头", "指标", "实测", "期望", "状态"], seg_rows))
    md.append("")
    md.append("### 机位位移（刚性背景）")
    md.append("")
    mrows = []
    for shot_id, m in analysis["motion"].items():
        mrows.append([shot_id, m.get("class"), m.get("jitter_rms_px"), m.get("max_step_px"),
                      m.get("drift_px"), m.get("scale_total_pct"), m.get("rot_total_deg"),
                      "是" if m.get("reliable") else "否（无刚性背景）"])
    md.append(_md_table(["镜头", "判定", "抖动 RMS(px)", "最大步进(px)", "漂移(px)",
                         "尺度变化(%)", "旋转(°)", "可信"], mrows))
    md.append("")
    md.append(f"- 切点：{analysis['cuts'] or '未检测到硬切'}")
    md.append(f"- 冻结段：{analysis['freeze_runs'] or '无'}")
    md.append(f"- 黑帧/白帧：{len(analysis['black_frames'])} / {len(analysis['white_frames'])}")
    md.append("")
    md.append("## 崩坏检查")
    md.append("")
    art_rows = [
        ["人脸存在率", f"{evaluation['metrics'].get('face_detected_ratio')}"],
        ["人脸面积占比 p50", f"{evaluation['metrics'].get('face_area_ratio_p50')}"],
        ["人脸锐度 p50", f"{evaluation['metrics'].get('face_sharpness_p50')}"],
        ["人脸尺度跳变 max", f"{evaluation['metrics'].get('face_scale_delta_max')}"],
        ["人脸曝光跳变 max", f"{evaluation['metrics'].get('face_luma_delta_max')}"],
        ["jawOpen p95", f"{evaluation['metrics'].get('mouth_open_p95')}"],
        ["头部偏转 p50", f"{evaluation['metrics'].get('head_yaw_abs_p50_deg')}°"],
        ["视线偏移 p50", f"{evaluation['metrics'].get('gaze_offset_abs_p50')}"],
        ["头发边缘不稳定度 p95", f"{evaluation['metrics'].get('hair_edge_instability_p95')}"],
        ["手部检测率", f"{evaluation['metrics'].get('hand_detected_ratio')}"],
        ["景深比（背景/人脸锐度）", f"{evaluation['metrics'].get('dof_ratio')}"],
        ["颗粒 sigma", f"{evaluation['metrics'].get('grain_sigma')}"],
        ["背景低细节占比", f"{evaluation['metrics'].get('bg_blob_like_ratio')}"],
        ["teal-orange 提示", f"{evaluation['metrics'].get('color.teal_orange_hint')}"],
    ]
    md.append(_md_table(["项", "实测"], art_rows))
    md.append("")
    md.append("检测器边界（必须如实告诉客户）：")
    for x in analysis["detection_limits"]:
        md.append(f"- {x}")
    md.append("")
    md.append("## 提示词逐条对账")
    md.append("")
    md.append(_md_table(["ID", "要求", "能力", "实测", "判据", "状态", "后期"], prompt_rows))
    md.append("")
    md.append("## 人工队列（15 秒内可拍板）")
    md.append("")
    if manual_rows:
        md.append(_md_table(["镜头", "检查项", "类型"], manual_rows))
    else:
        md.append("无。")
    md.append("")
    md.append("## 证据帧")
    md.append("")
    for name, path in evidence.items():
        if isinstance(path, str):
            md.append(f"- {name}: `{path}`")
    md.append("")
    md.append("## 使用方式")
    md.append("")
    md.append("```powershell")
    md.append(f"python review-kit/review_kit.py run --video \"{Path(video)}\" "
              f"--spec \"{Path(spec_path)}\" --out \"{out}\"")
    md.append("```")
    md.append("")
    (out / "report.md").write_text("\n".join(md), encoding="utf-8")

    return {"report_json": str(out / "report.json"), "report_md": str(out / "report.md"),
            "frames_csv": str(csv_path)}


def collect_evidence(video: str | Path, spec: dict, analysis: dict, evaluation: dict,
                     out_dir: str | Path) -> dict:
    out = Path(out_dir)
    ev_dir = out / "evidence"
    ev_dir.mkdir(parents=True, exist_ok=True)
    ev = {}
    # 联系表
    try:
        ev["contact_sheet"] = make_contact_sheet(video, analysis["probe"]["duration_s"],
                                                 ev_dir / "contact_sheet.jpg")["path"]
    except Exception as exc:
        ev["contact_sheet_error"] = str(exc)
    # 每段三帧
    for shot in spec.get("shots", []):
        t0 = float(shot["timecode"]["in_s"])
        t1 = float(shot["timecode"]["out_s"])
        for label, t in (("in", t0 + 0.4), ("mid", (t0 + t1) / 2), ("out", max(t0, t1 - 0.2))):
            try:
                path = extract_frame(video, t, ev_dir / f'{shot["shot_id"]}_{label}_{t:.2f}s.jpg')
                ev[f'{shot["shot_id"]}_{label}'] = path
            except Exception as exc:
                ev[f'{shot["shot_id"]}_{label}_error'] = str(exc)
    # 切点帧
    for i, t in enumerate(analysis["cuts"][:4]):
        try:
            ev[f"cut_{i}_{t:.2f}s"] = extract_frame(video, t, ev_dir / f"cut_{i}_{t:.2f}s.jpg")
        except Exception:
            pass
    # 指标最差帧
    records = analysis.get("_records", [])
    picks = []
    mouth = [(r["t"], r["jaw_open"]) for r in records if r.get("jaw_open") is not None]
    if mouth:
        picks.append(("max_mouth", max(mouth, key=lambda x: x[1])[0]))
    jump = [(r["t"], r["face_scale_delta"]) for r in records if r.get("face_scale_delta") is not None]
    if jump:
        picks.append(("max_face_scale_jump", max(jump, key=lambda x: x[1])[0]))
    expo = [(r["t"], r["face_luma_delta"]) for r in records if r.get("face_luma_delta") is not None]
    if expo:
        picks.append(("max_exposure_jump", max(expo, key=lambda x: x[1])[0]))
    sharp = [(r["t"], r["face_sharpness"]) for r in records if r.get("face_sharpness") is not None]
    if sharp:
        picks.append(("softest_face", min(sharp, key=lambda x: x[1])[0]))
    for name, t in picks:
        try:
            ev[name] = extract_frame(video, t, ev_dir / f"{name}_{t:.2f}s.jpg")
        except Exception:
            pass
    return ev


# ----------------------------------------------------------------------------
# CLI
# ----------------------------------------------------------------------------
def cmd_run(args):
    spec_path = Path(args.spec)
    spec = json.loads(spec_path.read_text(encoding="utf-8"))
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    print(f"[1/4] ffprobe + 逐帧分析: {args.video}")
    analysis = analyze_video(args.video, spec, Path(args.models))
    # 保留逐帧记录给 CSV 与证据帧（写报告前不序列化）
    evaluation = evaluate(spec, analysis)
    print(f"[2/4] 抽证据帧: {out / 'evidence'}")
    evidence = collect_evidence(args.video, spec, analysis, evaluation, out)
    print("[3/4] 写报告")
    paths = write_reports(args.video, spec, analysis, evaluation, out, evidence, spec_path)
    print("[4/4] 完成")
    print(json.dumps({"verdict": evaluation["verdict"]["code"],
                      "reason": evaluation["verdict"]["reason"],
                      **paths}, ensure_ascii=False, indent=2))
    return 0


def cmd_probe(args):
    p = probe_video(args.video)
    out = Path(args.out) if args.out else None
    if out:
        out.mkdir(parents=True, exist_ok=True)
        (out / "probe.json").write_text(json.dumps(p, ensure_ascii=False, indent=2), encoding="utf-8")
        print(str(out / "probe.json"))
    print(json.dumps(p, ensure_ascii=False, indent=2))
    return 0


def cmd_frames(args):
    p = probe_video(args.video)
    out = Path(args.out)
    out.mkdir(parents=True, exist_ok=True)
    sheet = make_contact_sheet(args.video, p["duration_s"], out / "contact_sheet.jpg", fps=args.fps)
    print(json.dumps(sheet, ensure_ascii=False, indent=2))
    return 0


def main(argv=None):
    ap = argparse.ArgumentParser(description="review-kit：生成式视频审片量具")
    sub = ap.add_subparsers(dest="cmd", required=True)

    r = sub.add_parser("run", help="完整审片：ffprobe + 抽帧 + 运动 + 崩坏 + 对账")
    r.add_argument("--video", required=True)
    r.add_argument("--spec", required=True)
    r.add_argument("--out", required=True)
    r.add_argument("--models", default=str(DEFAULT_MODEL_DIR))
    r.set_defaults(func=cmd_run)

    pr = sub.add_parser("probe", help="只做 ffprobe 实测")
    pr.add_argument("--video", required=True)
    pr.add_argument("--out")
    pr.set_defaults(func=cmd_probe)

    fr = sub.add_parser("frames", help="只出联系表")
    fr.add_argument("--video", required=True)
    fr.add_argument("--out", required=True)
    fr.add_argument("--fps", type=float, default=2.0)
    fr.set_defaults(func=cmd_frames)

    args = ap.parse_args(argv)
    return args.func(args)


if __name__ == "__main__":
    sys.exit(main())
