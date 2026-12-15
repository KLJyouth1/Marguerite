"""候选评分通道（工单 #38 · T4 轨缺口 TOP2 的「补 VLM 语义评分」半段）。

审计事实（工单 #36 §6）：审片量具是真实 subprocess（opencv/mediapipe 的 CV 读数），
但「提示词要求是否达成」靠的是规格声明 + CV 指标，**没有语义级打分**。

按调研结论（工单 #36/#38 的视频制片调研记录，本机 lane 产物、不随仓库发布）§3.5 做三层，
且必须承认各自的失效方式：

1. **规则层**（永远可得）：黑帧/冻结/时长/分辨率/音轨/量具 PASS-FAIL 计数 → 失败模式
   标签 + 对策。这是唯一在本机 4GB 显存约束下**保证**能跑的一层。
2. **特征层**（CPU 可得）：抽帧后的帧差动态度、相邻帧方差（闪烁）、Laplacian 清晰度、
   与参考图的色彩直方图相似度。缺 ffmpeg/numpy 就标 `unavailable`，不假装算过。
3. **VLM 层**（可选）：量化小模型（Qwen2.5-VL-3B Q4_K_M ≈2.0GB）按 checklist 打分。
   调研同时给了反例：VLM 裁判与人工一致率只有 69.5%–81.3%，
   **所以本层输出只用于候选排序，不输出「自动通过」**，放行必须人工终审。

综合分刻意**不给 pass/fail 判决**，只给 `rank` 排序值 + 标签；`autoPass` 恒为 False。
"""

from __future__ import annotations

import json
import re
from collections.abc import Mapping, Sequence
from typing import Any

__all__ = [
    "FAILURE_MODES",
    "DYNAMIC_FLOOR",
    "LAYER_WEIGHTS",
    "rule_findings",
    "frame_statistics",
    "feature_findings",
    "vlm_findings",
    "score_candidate",
]

#: 动态度下限（调研 §3.5 反例：冻结视频在「平滑/一致性」上满分但动态为 0）。
#: 低于此值一律贴 `frozen` 标签并把综合分封顶，别让它靠静态画面骗高分。
DYNAMIC_FLOOR = 0.004

#: 三层权重（缺失层不重新归一化，而是按 `weightsApplied` 如实说明只算了哪几层）。
LAYER_WEIGHTS = {"rules": 0.5, "features": 0.3, "vlm": 0.2}

#: 失败模式库（来源见模块头；每条挂「怎么检出」与「对策」，可检索、可回写 negative prompt）。
FAILURE_MODES: tuple[dict[str, str], ...] = (
    {
        "id": "identity_drift",
        "label": "串脸/身份漂移",
        "detect": "同一角色在镜头间身份特征不一致，或与参考图相似度过低",
        "countermeasure": "换绑定：给该角色补参考图（referenceAssetIds）并降动作幅度",
    },
    {
        "id": "scene_drift",
        "label": "场景漂移",
        "detect": "同 locationId 的镜头背景特征跳变",
        "countermeasure": "拆镜：地点变化处显式切镜，别在一个连续镜头里换景",
    },
    {
        "id": "plastic_light",
        "label": "塑料光",
        "detect": "高光饱和且纹理细节（Laplacian）偏低",
        "countermeasure": "提示词加材质与光位约束段；必要时换 provider",
    },
    {
        "id": "action_breakdown",
        "label": "动作软/高爆发崩坏",
        "detect": "帧差幅度分布出现尖峰后骤降",
        "countermeasure": "降动作幅度或拆成两镜；高爆发段单独出",
    },
    {
        "id": "frozen",
        "label": "冻结（假平滑）",
        "detect": f"平均帧差 < {DYNAMIC_FLOOR:g}，但平滑类指标满分",
        "countermeasure": "加运镜/主体位移；确认提示词没把镜头写成静帧",
    },
    {
        "id": "flicker",
        "label": "闪烁",
        "detect": "相邻帧差的方差异常大",
        "countermeasure": "降迭代/换种子；避免强对比剪辑点",
    },
    {
        "id": "subtitle_watermark",
        "label": "字幕/水印冒出",
        "detect": "无可靠自动检测器（量具标 UNVERIFIED，需人工看证据帧）",
        "countermeasure": "负面提示加「无字幕、无水印」；成片前人工抽查",
    },
    {
        "id": "camera_move_ignored",
        "label": "运镜冲突不执行",
        "detect": "实测刚性背景位移方向与 spec.camera_move 不符",
        "countermeasure": "一条提示词只写一种运镜；把位移强度写进约束段",
    },
    {
        "id": "small_edit_ignored",
        "label": "小修改被忽略",
        "detect": "与上一候选的差异集中在未改动区域",
        "countermeasure": "改用编辑式提示（严格编辑<视频N>，把A改成B）而不是重抽",
    },
    {
        "id": "duration_runaway",
        "label": "时长失控",
        "detect": "实测时长与请求/规格窗口偏差超容差",
        "countermeasure": "按 provider 原生时长档位取整；超限就拆镜",
    },
)

_MODE_BY_ID = {mode["id"]: mode for mode in FAILURE_MODES}


def _num(value: Any, default: float = 0.0) -> float:
    try:
        return float(value)
    except (TypeError, ValueError):
        return default


def rule_findings(review: Mapping[str, Any] | None) -> dict[str, Any]:
    """规则层：从量具汇总（`asset.review`）里出标签，0 读数就说 0 读数。"""
    review = review or {}
    counts = {str(k): int(v) for k, v in (review.get("counts") or {}).items()}
    verdict = str((review.get("verdict") or {}).get("code") or "")
    findings: list[dict[str, Any]] = []
    unverified: list[dict[str, Any]] = []

    def label(mode_id: str, status: str, evidence: str) -> None:
        mode = _MODE_BY_ID[mode_id]
        bucket = findings if status == "fail" else unverified
        bucket.append(
            {
                "id": mode_id,
                "label": mode["label"],
                "status": status,
                "evidence": evidence,
                "countermeasure": mode["countermeasure"],
                "layer": "rules",
            }
        )

    fails = review.get("failures") or []
    for item in fails:
        metric = str((item or {}).get("metric") or (item or {}).get("id") or "")
        if not metric:
            continue
        # 量具的失败项按指标名归到失败模式；归不上的保留原样，不硬套标签。
        mapped = {
            "duration": "duration_runaway",
            "camera_move": "camera_move_ignored",
            "motion": "action_breakdown",
            "identity": "identity_drift",
            "background": "scene_drift",
        }.get(metric)
        if mapped:
            label(mapped, "fail", str((item or {}).get("actual") or metric))
        else:
            findings.append(
                {
                    "id": f"kit:{metric}",
                    "label": metric,
                    "status": "fail",
                    "evidence": str((item or {}).get("actual") or ""),
                    "countermeasure": "按量具 report.md 的对账行定位",
                    "layer": "rules",
                }
            )

    for item in review.get("unverified") or []:
        metric = str((item or {}).get("metric") or (item or {}).get("id") or "")
        if metric in {"subtitle", "watermark"} or "字幕" in metric or "水印" in metric:
            label("subtitle_watermark", "unverified", "量具无可靠检测器（UNVERIFIED）")
        else:
            unverified.append(
                {
                    "id": f"unverified:{metric}",
                    "label": metric,
                    "status": "unverified",
                    "evidence": str((item or {}).get("note") or ""),
                    "countermeasure": "人工看证据帧",
                    "layer": "rules",
                }
            )

    for entry in review.get("blindMetrics") or []:
        unverified.append(
            {
                "id": f"blind:{entry}",
                "label": str(entry),
                "status": "unverified",
                "evidence": "检测器 0 读数（blind），不能当证据",
                "countermeasure": "换量具通道或人工确认",
                "layer": "rules",
            }
        )

    trustworthy = bool(review.get("readingsTrustworthy", True))
    score = 0.0
    if counts:
        judged = counts.get("PASS", 0) + counts.get("FAIL", 0)
        score = (counts.get("PASS", 0) / judged) if judged else 0.0
    if not counts or verdict in {"", "UNKNOWN"}:
        trustworthy = False
    return {
        "layer": "rules",
        "status": "available" if counts else "empty",
        "score": round(score, 4),
        "verdict": verdict,
        "counts": counts,
        "findings": findings,
        "unverified": unverified,
        "readingsTrustworthy": trustworthy,
        "note": (
            "规则层只用量具实测读数与契约声明，缺读数不补分"
            if trustworthy
            else "量具读数不可信（窗口错位/0 读数），规则分只做参考"
        ),
    }


def frame_statistics(frames: Sequence[Sequence[float]]) -> dict[str, Any]:
    """纯算术的帧统计（不依赖 numpy/opencv，帧灰度均值序列即可）。

    `frames` 是**按时间顺序**的每帧标量读数（灰度均值或亮度）。返回动态度、闪烁、
    黑帧比例。这些量是 VBench 口径的廉价近似，只用于粗筛，不当验收。
    """
    values = [_num(frame) for frame in frames]
    if len(values) < 2:
        return {
            "frames": len(values),
            "motionMean": None,
            "motionVariance": None,
            "flicker": None,
            "blackFrameRatio": (1.0 if values and values[0] < 4.0 else None),
            "status": "insufficient-frames",
        }
    deltas = [abs(values[i] - values[i - 1]) for i in range(1, len(values))]
    mean = sum(deltas) / len(deltas)
    variance = sum((d - mean) ** 2 for d in deltas) / len(deltas)
    black = sum(1 for v in values if v < 4.0) / len(values)
    return {
        "frames": len(values),
        "motionMean": round(mean, 6),
        "motionVariance": round(variance, 6),
        "flicker": round(variance, 6),
        "blackFrameRatio": round(black, 4),
        "status": "available",
    }


def feature_findings(
    stats: Mapping[str, Any] | None,
    *,
    reference_similarity: Mapping[str, float] | None = None,
    sharpness: float | None = None,
) -> dict[str, Any]:
    """特征层：帧统计 + 与参考图的相似度（CPU 可算，指标口径写清楚）。"""
    if not stats or stats.get("status") != "available":
        return {
            "layer": "features",
            "status": "unavailable",
            "score": None,
            "findings": [],
            "note": "抽帧或帧统计不可用（缺 ffmpeg/numpy，或帧数 <2）",
            "metrics": {"basis": "none"},
        }
    findings: list[dict[str, Any]] = []
    motion = _num(stats.get("motionMean"), -1.0)
    if 0 <= motion < DYNAMIC_FLOOR:
        findings.append(
            {
                **_MODE_BY_ID["frozen"],
                "status": "fail",
                "evidence": f"平均帧差 {motion:g} < 下限 {DYNAMIC_FLOOR:g}",
                "layer": "features",
            }
        )
    flicker = _num(stats.get("flicker"), 0.0)
    if motion > 0 and flicker > max(100.0, motion * 400.0):
        findings.append(
            {
                **_MODE_BY_ID["flicker"],
                "status": "fail",
                "evidence": f"帧差方差 {flicker:g}（均值 {motion:g}）",
                "layer": "features",
            }
        )
    if _num(stats.get("blackFrameRatio"), 0.0) > 0.2:
        findings.append(
            {
                "id": "black_frames",
                "label": "黑帧过多",
                "status": "fail",
                "evidence": f"黑帧比例 {stats.get('blackFrameRatio')}",
                "countermeasure": "检查首尾帧接线与转场设置",
                "layer": "features",
            }
        )
    scores: list[float] = []
    motion_component = min(1.0, motion / 8.0) if motion >= 0 else 0.0
    scores.append(motion_component)
    if sharpness is not None:
        sharp = _num(sharpness)
        if sharp < 40.0:
            findings.append(
                {
                    **_MODE_BY_ID["plastic_light"],
                    "status": "fail",
                    "evidence": f"Laplacian 方差 {sharp:g}（阈值 40）",
                    "layer": "features",
                }
            )
        scores.append(min(1.0, sharp / 200.0))
    identity = _num((reference_similarity or {}).get("identity"), -1.0)
    if reference_similarity and identity >= 0:
        if identity < 0.6:
            findings.append(
                {
                    **_MODE_BY_ID["identity_drift"],
                    "status": "fail",
                    "evidence": f"参考图相似度 {identity:g}（色彩直方图口径，非 CLIP/DINO）",
                    "layer": "features",
                }
            )
        scores.append(max(0.0, min(1.0, identity)))
    return {
        "layer": "features",
        "status": "available",
        "score": round(sum(scores) / len(scores), 4) if scores else None,
        "findings": findings,
        "metrics": {
            "basis": "frame-diff + histogram（CPU 近似，非 CLIP/DINO 特征）",
            "motionMean": stats.get("motionMean"),
            "flicker": stats.get("flicker"),
            "blackFrameRatio": stats.get("blackFrameRatio"),
            "sharpness": sharpness,
            "referenceSimilarity": dict(reference_similarity or {}),
            "dynamicFloor": DYNAMIC_FLOOR,
        },
        "note": "特征层只做候选粗筛；口径是帧差与直方图，不能替代人工看片",
    }


_VLM_CHECKLIST = (
    ("subject", "画面主体是否与提示词一致？"),
    ("action", "要求的动作是否真的发生？"),
    ("camera", "要求的运镜是否被执行？"),
    ("artifact", "是否出现字幕、水印、多余肢体等瑕疵？"),
)

#: 给调用方拼提示词用的公开别名（内容同上，改名不改义）。
VLM_CHECKLIST = _VLM_CHECKLIST


def vlm_findings(
    answer: str | Mapping[str, Any] | None,
    *,
    prompt_text: str = "",
    configured: bool = False,
) -> dict[str, Any]:
    """VLM 层：把裁判模型的回答收成结构化分（没配置就诚实标 unavailable）。"""
    if answer is None:
        return {
            "layer": "vlm",
            "status": "unavailable" if not configured else "empty",
            "score": None,
            "findings": [],
            "note": (
                "未配置可用的视觉语言模型通道（MARGUERITE_VLM_* / provider.json.vlm）。"
                "4GB 显存下可行方案是 Qwen2.5-VL-3B 的 Q4_K_M 量化（约 2.0GB）或纯 CPU；"
                "本次按规则+特征层降级评分，不做语义判定。"
            ),
            "checklist": [
                {"id": key, "question": question, "answer": None}
                for key, question in _VLM_CHECKLIST
            ],
        }
    data: Mapping[str, Any]
    if isinstance(answer, Mapping):
        data = answer
    else:
        match = re.search(r"\{.*\}", str(answer), re.S)
        try:
            data = json.loads(match.group(0)) if match else {}
        except json.JSONDecodeError:
            data = {}
    items: list[dict[str, Any]] = []
    values: list[float] = []
    findings: list[dict[str, Any]] = []
    for key, question in _VLM_CHECKLIST:
        raw = data.get(key)
        value: float | None
        note = ""
        if isinstance(raw, Mapping):
            value = _num(raw.get("score"), -1.0) if raw.get("score") is not None else None
            note = str(raw.get("reason") or "")
        elif isinstance(raw, (int, float)):
            value = _num(raw)
        elif isinstance(raw, str) and re.search(r"\d", raw):
            value = _num(re.search(r"\d+(?:\.\d+)?", raw).group(0))  # type: ignore[union-attr]
        else:
            value = None
        if value is not None and value >= 0:
            values.append(max(0.0, min(1.0, value / (100.0 if value > 1.0 else 1.0))))
            if key == "artifact" and value < 0.6:
                findings.append(
                    {
                        **_MODE_BY_ID["subtitle_watermark"],
                        "status": "fail",
                        "evidence": f"VLM 判瑕疵 {value:g}" + (f"：{note}" if note else ""),
                        "layer": "vlm",
                    }
                )
            if key in {"subject", "action"} and value < 0.5:
                findings.append(
                    {
                        "id": f"vlm_{key}",
                        "label": f"提示词要求未达成（{key}）",
                        "status": "fail",
                        "evidence": f"VLM 判 {value:g}" + (f"：{note}" if note else ""),
                        "countermeasure": "按缺失项补约束段或换参考图后重抽",
                        "layer": "vlm",
                    }
                )
        items.append({"id": key, "question": question, "answer": value, "reason": note})
    return {
        "layer": "vlm",
        "status": "available" if values else "empty",
        "score": round(sum(values) / len(values), 4) if values else None,
        "findings": findings,
        "checklist": items,
        "note": (
            "VLM 裁判与人工一致率有限（公开标注约 69.5%–81.3%），"
            "本层只用于候选排序，不作为放行依据"
        ),
        "authority": "rank-only",
    }


def score_candidate(
    *,
    rules: Mapping[str, Any],
    features: Mapping[str, Any] | None = None,
    vlm: Mapping[str, Any] | None = None,
) -> dict[str, Any]:
    """综合三层 → 排序值 + 标签。**不输出自动通过**。"""
    layers = [rules, features or {"status": "unavailable", "score": None}, vlm or {"status": "unavailable", "score": None}]
    used: dict[str, float] = {}
    total = 0.0
    for layer in layers:
        name = str(layer.get("layer") or "")
        score = layer.get("score")
        if str(layer.get("status")) in {"available", "empty"} and isinstance(score, (int, float)):
            weight = LAYER_WEIGHTS.get(name, 0.0)
            used[name] = weight
            total += float(score) * weight
    norm = sum(used.values())
    rank = round(total / norm, 4) if norm else None
    findings: list[dict[str, Any]] = []
    for layer in layers:
        findings.extend(layer.get("findings") or [])
    frozen = any(str(item.get("id")) == "frozen" for item in findings)
    if frozen and isinstance(rank, float):
        rank = round(min(rank, 0.39), 4)
    return {
        "rank": rank,
        "autoPass": False,
        "weightsApplied": used,
        "weightsDeclared": dict(LAYER_WEIGHTS),
        "layers": {str(layer.get("layer")): {
            "status": layer.get("status"),
            "score": layer.get("score"),
            "note": layer.get("note"),
            "metrics": layer.get("metrics"),
            "authority": layer.get("authority"),
        } for layer in layers},
        "labels": [
            {
                "id": item.get("id"),
                "label": item.get("label"),
                "status": item.get("status"),
                "layer": item.get("layer"),
                "evidence": item.get("evidence"),
                "countermeasure": item.get("countermeasure"),
            }
            for item in findings
        ],
        "unverified": [
            item for item in (rules.get("unverified") or []) if item.get("status") == "unverified"
        ],
        "decision": "needs-human-review",
        "note": (
            "自动评分只做粗筛排序，放行必须人工终审；"
            "缺层按已算出的层归一，不补一个看起来合理的分"
        ),
    }
