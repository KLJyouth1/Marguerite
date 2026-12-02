"""整片合成与交付：剪辑计划、FFmpeg 命令清单、EDL、交付五件套、整片审片聚合。

PRD 依据（docs/prd/2026-11-17-short-drama-episode.md F6/F8 + AC-09/10/11）：
- 不新造执行引擎：合成输出**真实可执行的 FFmpeg 命令清单**（PRD F6 规则 1 明确
  允许「或 FFmpeg 命令清单」形态），执行与探针由媒体面（media.edit.state / ffmpeg）
  完成；本模块负责计划、对账与交付判定。
- 交付物五件套（缺一不称完成）：整片 MP4 + 剧本导出 + EDL 时间码表 + 整片审片
  报告 + 资产台账清单。``check_deliverables`` 逐项验存在与非空。
- 转场不超过两种；音画同步抽查首/中/尾三帧记入审片报告的 unverified 抽查清单。
- 诚实降级（AC-11）：任一环节走动态分镜（kenburns）时，报告显著标注
  「非实拍成片」；时长/分辨率等未实测项如实列 ``unverified``，不假装已测。
"""

from __future__ import annotations

from dataclasses import asdict, dataclass, field
from typing import Any, Optional

from .screenplay import Episode

# 允许的转场种类上限（PRD F6 规则 4：转场不超过两种）。
MAX_TRANSITION_KINDS = 2
# 整片时长验收口径（PRD §1.3）。
FINAL_SEC_TARGET = 600.0
FINAL_SEC_TOLERANCE = 60.0

DELIVERABLE_KEYS = ("finals.mp4", "script", "edl", "reviewReport", "assetLedger")

DEGRADED_LABEL = "非实拍成片：动态分镜（首帧图 + 运镜）"


class DeliveryError(Exception):
    def __init__(self, code: str, message: str) -> None:
        self.code = code
        super().__init__(message)


@dataclass
class ClipInput:
    """已审片通过的镜头成片片段（或降级动态分镜片段）。"""

    shot_id: str
    path: str
    duration_sec: float
    degraded: bool = False

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


@dataclass
class EditPlan:
    """合成计划：顺序拼接 + 片头/片尾卡 + 字幕烧录；附 FFmpeg 命令清单。"""

    episode_id: str
    segments: list[ClipInput]
    transitions: list[str] = field(default_factory=list)
    ffmpeg_commands: list[str] = field(default_factory=list)
    degraded_any: bool = False
    warnings: list[str] = field(default_factory=list)

    def to_dict(self) -> dict[str, Any]:
        return {
            "episodeId": self.episode_id,
            "segments": [s.to_dict() for s in self.segments],
            "transitions": list(self.transitions),
            "ffmpegCommands": list(self.ffmpeg_commands),
            "degradedAny": self.degraded_any,
            "warnings": list(self.warnings),
        }


def build_edit_plan(
    episode: Episode,
    clips: list[ClipInput],
    *,
    title_card: str = "",
    credits_card: str = "",
    subtitle_filter: str = "",
) -> EditPlan:
    """按剧本镜序出合成计划。缺片段/顺序不符直接拒绝（不静默跳镜）。"""
    script_order = [s.id for sc in episode.scenes for s in sc.shots]
    clip_order = [c.shot_id for c in clips]
    if set(clip_order) != set(script_order) or len(clip_order) != len(script_order):
        missing = [s for s in script_order if s not in clip_order]
        extra = [s for s in clip_order if s not in script_order]
        raise DeliveryError(
            "CLIP_MISMATCH",
            f"片段与剧本镜序不符：缺 {missing} 多 {extra}（缺镜不合成，不静默跳镜）",
        )
    by_id = {c.shot_id: c for c in clips}
    ordered = [by_id[sid] for sid in script_order]
    total = sum(c.duration_sec for c in ordered)
    warnings: list[str] = []
    if abs(total - episode.target_sec) > FINAL_SEC_TOLERANCE:
        warnings.append(f"预计成片时长 {total:.1f}s 偏离目标 {episode.target_sec:.0f}s 超过 ±{FINAL_SEC_TOLERANCE:.0f}s")

    transitions: list[str] = ["cut", "crossfade"]  # 全片仅允许这两种
    cmds: list[str] = []
    # concat demuxer 清单：片头卡 / 正片镜序 / 片尾卡，一条命令完成拼接与字幕烧录。
    concat_entries = []
    if title_card:
        concat_entries.append(f"file '{title_card}'")
    for c in ordered:
        concat_entries.append(f"file '{c.path}'")
    if credits_card:
        concat_entries.append(f"file '{credits_card}'")
    vf = f'\"{subtitle_filter}\"' if subtitle_filter else ""
    cmds.append("ffmpeg -f concat -safe 0 -i concat.txt "
                + (f"-vf {vf} " if vf else "")
                + "-c:v libx264 -c:a aac finals.mp4")
    cmds.append("# concat.txt 内容（随计划落盘）:")
    cmds.extend(concat_entries)
    degraded_any = any(c.degraded for c in ordered)
    if degraded_any:
        warnings.append(DEGRADED_LABEL)
    return EditPlan(
        episode_id=episode.episode_id,
        segments=ordered,
        transitions=transitions,
        ffmpeg_commands=cmds,
        degraded_any=degraded_any,
        warnings=warnings,
    )


def export_edl(plan: EditPlan) -> str:
    """CMX3600 风格 EDL 时间码表（简化：每镜一条记录，秒制时间码）。"""

    def tc(sec: float) -> str:
        h = int(sec // 3600)
        m = int((sec % 3600) // 60)
        s = sec % 60
        return f"{h:02d}:{m:02d}:{s:06.3f}"

    lines = [f"TITLE: {plan.episode_id}", "FCM: NON-DROP FRAME", ""]
    cursor = 0.0
    for i, seg in enumerate(plan.segments, start=1):
        end = cursor + seg.duration_sec
        lines.append(f"{i:03d}  {'KB' if seg.degraded else 'V'}     C        {tc(cursor)} {tc(end)} {tc(0.0)} {tc(seg.duration_sec)}")
        lines.append(f"* FROM CLIP NAME: {seg.path}")
        if seg.degraded:
            lines.append(f"* {DEGRADED_LABEL}")
        lines.append("")
        cursor = end
    lines.append(f"* TOTAL: {tc(cursor)}")
    return "\n".join(lines)


@dataclass
class DeliveryReport:
    """交付判定。``complete=False`` 时 ``missing`` 逐项列缺；降级标注如实透传。"""

    episode_id: str
    complete: bool
    missing: list[str]
    degraded_any: bool
    final_sec: Optional[float]
    notes: list[str]
    unverified: list[str]  # 未实测项如实列出（PRD §8：不假装已测）

    def to_dict(self) -> dict[str, Any]:
        return asdict(self)


def check_deliverables(paths: dict[str, str], plan: EditPlan, *,
                       final_sec: Optional[float] = None,
                       review_hard_fail: Optional[list[str]] = None) -> DeliveryReport:
    """交付五件套对账。``paths`` 键：finals.mp4 / script / edl / reviewReport / assetLedger。"""
    import os

    missing: list[str] = []
    for key in DELIVERABLE_KEYS:
        p = paths.get(key)
        if not p or not os.path.isfile(p) or os.path.getsize(p) == 0:
            missing.append(key)
    notes: list[str] = []
    unverified: list[str] = []
    if final_sec is None:
        unverified.append("成片时长未实测（需 ffprobe 探针）")
    elif abs(final_sec - FINAL_SEC_TARGET) > FINAL_SEC_TOLERANCE:
        notes.append(f"成片时长 {final_sec:.1f}s 超出 600s±60s 验收口径")
    if review_hard_fail:
        notes.append(f"整片审片 hard_fail 非空（{len(review_hard_fail)} 项），交付状态=不通过")
    # 音画同步抽查位：首/中/尾三帧，本模块无解码器，只能如实列为人工核对项。
    unverified.append("音画同步抽查（首/中/尾三帧）：需播放器/解码器，列为人工核对项")
    if plan.degraded_any:
        notes.append(DEGRADED_LABEL)
    return DeliveryReport(
        episode_id=plan.episode_id,
        complete=not missing and not review_hard_fail,
        missing=missing,
        degraded_any=plan.degraded_any,
        final_sec=final_sec,
        notes=notes,
        unverified=unverified,
    )
