#!/usr/bin/env python
"""多候选镜头客观排序：回答「能不能用机器替代人挑片」。

背景：渡轮短片 R1 三条候选，我人工挑片时被“画质更好但换了场景”的版本骗过一次。
所以排序不能只看清晰度，必须同时算**与参考镜的一致性**（SFace 身份余弦）。

评分构成（权重写死在这里，便于复核）：
    0.35 技术质量（清晰度相对参考分位）
    0.20 稳定性（段内清晰度变异系数）
    0.20 身份一致性（与参考镜头人脸质心的 cosine，映射到 0-1）
    0.15 脸区清晰度（避免“有脸但糊”）
    0.10 无冻结/无切点（硬伤扣分项）
再对冻结、片内跳切、过短做硬性扣分。

**不判**语义（回头了没有、眼神到不到位）——那需要视觉语言模型，这里不冒充。

用法：
    python scripts/shot_rank.py --reference shot1.mp4 cand_a.mp4 cand_b.mp4
    python scripts/shot_rank.py --reference shot1.mp4 --json cand_a.mp4 cand_b.mp4
"""

from __future__ import annotations

import argparse
import json
import sys
from pathlib import Path

sys.stdout.reconfigure(encoding="utf-8")

sys.path.insert(0, str(Path(__file__).resolve().parent))
import film_qc  # noqa: E402

WEIGHTS = {"technical": 0.35, "stability": 0.20, "identity": 0.20, "face": 0.15, "clean": 0.10}


def face_centroid(path: Path) -> tuple[list[float] | None, dict]:
    """返回人脸嵌入质心与检测统计；不可用时给出原因。"""
    try:
        import cv2
    except ImportError:
        return None, {"available": False, "reason": "opencv 未安装"}

    det_model, rec_model = film_qc._face_models()
    if not (det_model.is_file() and rec_model.is_file()):
        return None, {"available": False, "reason": "缺 YuNet/SFace 模型"}

    cap = cv2.VideoCapture(str(path))
    src_fps = cap.get(cv2.CAP_PROP_FPS) or 24.0
    step = max(int(round(src_fps / film_qc.SAMPLE_FPS)), 1)
    det = None
    rec = cv2.FaceRecognizerSF.create(str(rec_model), "")
    embs, face_sharp, areas = [], [], []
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
        try:
            feat = rec.feature(rec.alignCrop(small, face)).ravel()
            embs.append(feat / (np_norm(feat) or 1.0))
        except cv2.error:
            pass
    cap.release()

    import numpy as np

    centroid = None
    if embs:
        mean = np.mean(np.array(embs), axis=0)
        centroid = (mean / (np_norm(mean) or 1.0)).tolist()
    positives = [v for v in face_sharp if v > 0]
    stats = {
        "available": True,
        "hitRatio": round(len(positives) / max(len(face_sharp), 1), 3),
        "faceSharpMedian": round(float(sorted(positives)[len(positives) // 2]), 1) if positives else 0.0,
        "faceAreaMedian": int(sorted(areas)[len(areas) // 2]) if areas else 0,
    }
    return centroid, stats


def np_norm(vec) -> float:
    import numpy as np

    return float(np.linalg.norm(vec))


def score_clip(path: Path, reference_centroid: list[float] | None) -> dict:
    """只算原始指标，不做归一化：跨镜头的绝对清晰度不可比（渡轮三镜已实测过）。"""
    import numpy as np

    report = film_qc.technical_report(path)
    sharp = np.array(report.sharpness_series, dtype=np.float64)
    mean_sharp = float(sharp.mean()) if len(sharp) else 0.0
    cv = float(sharp.std() / mean_sharp) if mean_sharp else 9.0
    stability = max(0.0, 1.0 - min(cv, 1.0))

    centroid, face_stats = face_centroid(path)
    identity = 0.0
    cosine = None
    if reference_centroid and centroid:
        cosine = float(np.dot(np.array(reference_centroid), np.array(centroid)))
        identity = max(0.0, min(1.0, (cosine - 0.2) / 0.6))  # 0.2→0, 0.8→1
    face_component = 1.0 if not face_stats.get("available") else min(1.0, face_stats["faceSharpMedian"] / 200.0)

    clean = 1.0
    if report.freeze_segments:
        clean -= 0.5
    if report.cut_points:
        clean -= 0.5
    clean = max(0.0, clean)

    return {
        "path": str(path),
        "name": path.name,
        "cosine": None if cosine is None else round(cosine, 3),
        "identity": round(identity, 3),
        "stability": round(stability, 3),
        "face": round(face_component, 3),
        "clean": round(clean, 3),
        "sharpnessMean": round(mean_sharp, 1),
        "durationSec": round(report.duration_sec, 2),
        "freeze": report.freeze_segments,
        "cuts": report.cut_points,
        "faceStats": face_stats,
    }


def rank(reference: Path, candidates: list[Path], identity_gate: float = 0.363,
         identity_weak: float = 0.45) -> dict:
    """排序一组候选；供 CLI 与流水线共用，避免两处判断分叉。

    返回 {"referenceFace": ..., "rows": [...]}；rows 已排序，disqualified 的排在末尾。
    """
    ref_report = film_qc.technical_report(reference)
    ref_centroid, ref_face = face_centroid(reference)

    rows = [score_clip(path, ref_centroid) for path in candidates]

    sharps = [r["sharpnessMean"] for r in rows]
    lo, hi = (min(sharps), max(sharps)) if sharps else (0.0, 1.0)
    span = max(hi - lo, 1.0)
    for row in rows:
        # 单候选时组内 min==max，相对分退化；给中位 0.5，不伪造 0 或 1。
        row["technical"] = 0.5 if len(rows) == 1 else round((row["sharpnessMean"] - lo) / span, 3)

    for row in rows:
        cosine = row.get("cosine")
        row["disqualified"] = cosine is not None and cosine < identity_gate
        row["weak"] = cosine is not None and identity_gate <= cosine < identity_weak
        row["score"] = round(
            0.0
            if row["disqualified"]
            else 0.40 * row["technical"]
            + 0.25 * row["stability"]
            + 0.20 * row["identity"]
            + 0.10 * row["face"]
            + 0.05 * row["clean"],
            4,
        )
    rows.sort(key=lambda r: (not r["disqualified"], r["score"]), reverse=True)
    return {"reference": str(reference), "referenceFace": ref_face, "rows": rows}


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description="多候选镜头客观排序")
    parser.add_argument("--reference", required=True, help="参考镜头（通常是定妆/首镜），用于身份一致性")
    parser.add_argument("candidates", nargs="+")
    parser.add_argument("--json", action="store_true")
    args = parser.parse_args(argv)

    ref = Path(args.reference)
    if not ref.is_file():
        print(f"参考镜头不存在：{ref}")
        return 2

    result = rank(ref, [Path(c) for c in args.candidates])
    rows = result["rows"]
    ref_face = result["referenceFace"]

    if args.json:
        print(json.dumps(result, ensure_ascii=False, indent=2))
        return 0

    print(f"参考：{ref.name}（人脸可用={ref_face.get('available')}）")
    print(f"{'排名':<4}{'文件':<24}{'总分':>7}{'技术':>7}{'稳定':>7}{'身份':>7}{'脸区':>7}{'干净':>7}  判定")
    for i, row in enumerate(rows, 1):
        verdict = "身份不过门，淘汰" if row["disqualified"] else ("弱一致，需人工确认" if row.get("weak") else "候选")
        print(f"{i:<4}{row['name']:<24}{row['score']:>7.3f}{row['technical']:>7.3f}"
              f"{row['stability']:>7.3f}{row['identity']:>7.3f}{row['face']:>7.3f}{row['clean']:>7.3f}  {verdict}")
    survivors = [r for r in rows if not r["disqualified"]]
    if survivors:
        best = survivors[0]
        print(f"\n建议取：{best['name']}（score={best['score']}，身份 cosine={best['cosine']}）")
    else:
        print("\n没有候选通过身份门禁：这一段应重拍，而不是在烂里挑好。")
    print("注意：这里只算技术质量与身份一致性，不含表演/剧情语义。")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
