"""Studio EDL / sequence 的纯迁移与校验（不做 ffmpeg 渲染）。

canonical 结构：``sequence.tracks[].clips[]``，时间单位为秒。旧项目没有
sequence 时，由 ``shots + selectedClipAssetId``（含旧 UI 的候选回退）派生
首尾相接的 clips；Shot 的创作语义、候选资产与 lineage 均不复制进 clip。

前端 ``webui/src/studio/edl.ts`` 与本模块共享错误码和字段约定；本模块只
返回字段级错误字符串，不依赖 StudioValidationError，避免循环导入。
"""

from __future__ import annotations

import math
from typing import Any, Callable, Iterable

SEQUENCE_SCHEMA_VERSION = 1
DEFAULT_SEQUENCE_FPS = 24.0
DEFAULT_IMAGE_CLIP_DURATION_SEC = 5.0
TRACK_KINDS = {"video", "audio"}
TRANSITION_TYPES = {"cut", "match_cut", "dissolve", "fade", "wipe", "none"}

MediaExists = Callable[[dict[str, Any]], bool]


def _record(value: Any) -> dict[str, Any]:
    return value if isinstance(value, dict) else {}


def _text(value: Any) -> str:
    return value.strip() if isinstance(value, str) else ""


def _number(value: Any) -> float | int | None:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    if not math.isfinite(float(value)):
        return None
    return value


def _positive_number(value: Any) -> float | int | None:
    number = _number(value)
    return number if number is not None and number > 0 else None


def _asset_duration(asset: dict[str, Any] | None) -> float | int | None:
    return _positive_number((asset or {}).get("durationSec"))


def _shot_duration(shot: dict[str, Any] | None) -> float | int | None:
    if not shot:
        return None
    direct = _positive_number(shot.get("durationSec"))
    if direct is not None:
        return direct
    return _positive_number(_record(shot.get("stage")).get("durationSec"))


def _asset_shot_id(asset: dict[str, Any] | None) -> str:
    return _text(_record((asset or {}).get("lineage")).get("shotId"))


def _candidate_for_shot(
    shot: dict[str, Any], assets: list[dict[str, Any]]
) -> dict[str, Any] | None:
    shot_id = _text(shot.get("id"))
    videos = [
        asset
        for asset in assets
        if _text(asset.get("id")) and asset.get("kind") == "video"
    ]
    selected_id = _text(shot.get("selectedClipAssetId"))
    selected = next((asset for asset in videos if _text(asset.get("id")) == selected_id), None)
    if selected is not None:
        return selected
    candidates = [asset for asset in videos if _asset_shot_id(asset) == shot_id]
    # 与旧前端一致：selected 缺失/无效时回退到本镜最近生成的候选。
    return max(
        enumerate(candidates),
        key=lambda item: (_text(item[1].get("createdAt")), -item[0]),
        default=(0, None),
    )[1]


def create_sequence() -> dict[str, Any]:
    return {
        "id": "seq_main",
        "version": SEQUENCE_SCHEMA_VERSION,
        "fps": DEFAULT_SEQUENCE_FPS,
        "timeUnit": "seconds",
        "tracks": [
            {"id": "video", "kind": "video", "index": 0, "clips": []},
            {"id": "audio", "kind": "audio", "index": 1, "clips": []},
        ],
    }


def legacy_sequence(
    assets: list[dict[str, Any]] | None, shots: list[dict[str, Any]] | None
) -> dict[str, Any]:
    assets = [asset for asset in (assets or []) if isinstance(asset, dict)]
    shots = [shot for shot in (shots or []) if isinstance(shot, dict)]
    sequence = create_sequence()
    video_track = sequence["tracks"][0]
    cursor = 0.0
    for index, shot in enumerate(shots):
        shot_id = _text(shot.get("id"))
        asset = _candidate_for_shot(shot, assets)
        asset_id = _text((asset or {}).get("id"))
        if not shot_id or not asset_id:
            continue
        duration = (
            _asset_duration(asset)
            or _shot_duration(shot)
            or DEFAULT_IMAGE_CLIP_DURATION_SEC
        )
        clip: dict[str, Any] = {
            "id": f"clip_{shot_id or index + 1}",
            "assetId": asset_id,
            "shotId": shot_id,
            "track": video_track["id"],
            "sourceIn": 0,
            "sourceOut": duration,
            "timelineStart": cursor,
            "duration": duration,
            "enabled": True,
            "volume": 1,
            "muted": False,
        }
        if "transitionIn" in shot:
            clip["transition"] = copy_transition(shot.get("transitionIn"))
        video_track["clips"].append(clip)
        cursor += float(duration)
    return sequence


def copy_transition(raw: Any) -> Any:
    if raw is None:
        return None
    if isinstance(raw, str):
        return {"type": raw}
    if isinstance(raw, dict):
        return dict(raw)
    return raw


def _infer_track_kind(track_id: Any, raw_kind: Any) -> str:
    if raw_kind in TRACK_KINDS:
        return raw_kind
    text = _text(track_id).lower()
    if text.startswith("a") and (text == "a" or text[1:].isdigit()):
        return "audio"
    return "video"


def _default_track_id(kind: str, index: int) -> str:
    return kind if index == 0 else f"{kind}_{index + 1}"


def normalize_sequence(
    raw: Any,
    assets: list[dict[str, Any]] | None = None,
    shots: list[dict[str, Any]] | None = None,
    *,
    migrate_legacy: bool = True,
) -> dict[str, Any]:
    """补安全默认值；非法显式值保留给 validate_sequence 报错。"""
    assets = [asset for asset in (assets or []) if isinstance(asset, dict)]
    shots = [shot for shot in (shots or []) if isinstance(shot, dict)]
    if raw is None:
        return legacy_sequence(assets, shots) if migrate_legacy else create_sequence()
    if not isinstance(raw, dict):
        sequence = create_sequence()
        sequence["normalizationErrors"] = ["sequence 必须是对象"]
        return sequence

    fps = raw.get("fps", DEFAULT_SEQUENCE_FPS)
    numeric_fps = _number(fps)
    conversion_fps = (
        float(numeric_fps)
        if numeric_fps is not None and numeric_fps > 0
        else DEFAULT_SEQUENCE_FPS
    )
    raw_unit = raw.get("timeUnit", raw.get("unit"))
    frames = raw_unit in {"frames", "frame"}
    errors: list[str] = []
    if raw_unit is not None and raw_unit not in {
        "seconds", "second", "frames", "frame"
    }:
        errors.append(f"不支持的时间单位：{raw_unit}")

    def seconds(value: Any) -> Any:
        if not frames:
            return value
        number = _number(value)
        return number / conversion_fps if number is not None else value

    def normalize_clip(
        raw_clip: Any,
        index: int,
        track: dict[str, Any],
        cursor: float,
    ) -> dict[str, Any] | None:
        if not isinstance(raw_clip, dict):
            errors.append(f"clips[{index}] 必须是对象")
            return None
        asset_id = raw_clip.get("assetId")
        asset = next((item for item in assets if _text(item.get("id")) == _text(asset_id)), None)
        shot_id = raw_clip.get("shotId")
        if shot_id is None:
            shot_id = _asset_shot_id(asset) or None
        source_in = seconds(raw_clip.get("sourceIn", 0))
        numeric_in = _number(source_in)
        known_in = float(numeric_in) if numeric_in is not None else 0.0

        source_out = seconds(raw_clip.get("sourceOut"))
        if "sourceOut" not in raw_clip:
            requested_duration = _positive_number(seconds(raw_clip.get("duration")))
            if requested_duration is not None:
                source_out = known_in + float(requested_duration)
            else:
                media_duration = _asset_duration(asset)
                if media_duration is not None and float(media_duration) > known_in:
                    source_out = float(media_duration)
                else:
                    shot = next(
                        (item for item in shots if _text(item.get("id")) == _text(shot_id)),
                        None,
                    )
                    source_out = known_in + float(
                        _shot_duration(shot) or DEFAULT_IMAGE_CLIP_DURATION_SEC
                    )

        duration = seconds(raw_clip.get("duration"))
        if "duration" not in raw_clip:
            numeric_out = _number(source_out)
            duration = (
                float(numeric_out) - known_in
                if numeric_out is not None
                else _shot_duration(next(
                    (item for item in shots if _text(item.get("id")) == _text(shot_id)), None
                )) or _asset_duration(asset) or DEFAULT_IMAGE_CLIP_DURATION_SEC
            )
        timeline_start = seconds(raw_clip.get("timelineStart", cursor))
        transition = copy_transition(raw_clip.get("transition", raw_clip.get("transitionIn")))
        clip = dict(raw_clip)
        clip.update(
            {
                "id": raw_clip.get("id", f"clip_{track['id']}_{index + 1}"),
                "assetId": raw_clip.get("assetId", ""),
                "shotId": shot_id,
                "track": (
                    track["id"]
                    if raw_clip.get("track") in {None, track["kind"], track["id"]}
                    or (
                        isinstance(raw_clip.get("track"), int)
                        and not isinstance(raw_clip.get("track"), bool)
                    )
                    else raw_clip.get("track")
                ),
                "sourceIn": source_in,
                "sourceOut": source_out,
                "timelineStart": timeline_start,
                "duration": duration,
                "enabled": raw_clip.get("enabled", True),
                "volume": raw_clip.get("volume", 1),
                "muted": raw_clip.get("muted", False),
            }
        )
        if transition is not None:
            clip["transition"] = transition
        return clip

    tracks: list[dict[str, Any]] = []
    raw_tracks = raw.get("tracks")
    has_nested = isinstance(raw_tracks, list)
    if raw_tracks is not None and not has_nested:
        errors.append("sequence.tracks 必须是数组")
    if has_nested:
        for track_index, raw_track in enumerate(raw_tracks):
            if not isinstance(raw_track, dict):
                errors.append(f"sequence.tracks[{track_index}] 必须是对象")
                continue
            inferred_kind = _infer_track_kind(raw_track.get("id"), raw_track.get("kind"))
            kind = raw_track.get("kind", inferred_kind)
            track_id = raw_track.get("id", _default_track_id(inferred_kind, track_index))
            track = {
                "id": track_id,
                "kind": kind,
                "index": track_index,
                "clips": [],
            }
            raw_clips = raw_track.get("clips", [])
            if not isinstance(raw_clips, list):
                errors.append(f"sequence.tracks[{track_index}].clips 必须是数组")
                raw_clips = []
            cursor = 0.0
            for clip_index, raw_clip in enumerate(raw_clips):
                clip = normalize_clip(raw_clip, clip_index, track, cursor)
                if clip is not None:
                    track["clips"].append(clip)
                    start = _number(clip["timelineStart"])
                    duration = _number(clip["duration"])
                    if start is not None and duration is not None and duration >= 0:
                        cursor = float(start) + float(duration)
            tracks.append(track)

    flat_clips = raw.get("clips")
    if flat_clips is not None:
        if not isinstance(flat_clips, list):
            errors.append("sequence.clips 必须是数组")
        else:
            if not tracks:
                tracks = [
                    {"id": "video", "kind": "video", "index": 0, "clips": []},
                    {"id": "audio", "kind": "audio", "index": 1, "clips": []},
                ]
            cursors: dict[str, float] = {}
            for clip_index, raw_clip in enumerate(flat_clips):
                if not isinstance(raw_clip, dict):
                    errors.append(f"clips[{clip_index}] 必须是对象")
                    continue
                ref = raw_clip.get("track")
                track: dict[str, Any] | None = None
                if isinstance(ref, int) and not isinstance(ref, bool):
                    if 0 <= ref < len(tracks):
                        track = tracks[ref]
                else:
                    text = _text(ref)
                    track = next((item for item in tracks if _text(item["id"]) == text), None)
                    if track is None:
                        same_kind = [item for item in tracks if item["kind"] == text]
                        if len(same_kind) == 1:
                            track = same_kind[0]
                if track is None:
                    track = next((item for item in tracks if item["kind"] == "video"), tracks[0])
                cursor = cursors.get(_text(track["id"]), 0.0)
                clip = normalize_clip(raw_clip, clip_index, track, cursor)
                if clip is not None:
                    track["clips"].append(clip)
                    start = _number(clip["timelineStart"])
                    duration = _number(clip["duration"])
                    if start is not None and duration is not None and duration >= 0:
                        cursors[_text(track["id"])] = float(start) + float(duration)

    if not has_nested and flat_clips is None and raw_tracks is None:
        # 空壳 EDL 按旧项目选片派生；显式 tracks:[] 才表示用户清空。
        tracks = legacy_sequence(assets, shots)["tracks"]

    sequence = dict(raw)
    sequence.update(
        {
            "id": raw.get("id", "seq_main"),
            "version": raw.get("version", raw.get("schemaVersion", SEQUENCE_SCHEMA_VERSION)),
            "fps": fps,
            "timeUnit": "seconds",
            "tracks": tracks,
        }
    )
    if errors:
        sequence["normalizationErrors"] = errors
    else:
        sequence.pop("normalizationErrors", None)
    return sequence


def all_clips(sequence: dict[str, Any]) -> Iterable[tuple[dict[str, Any], dict[str, Any], str]]:
    for track_index, track in enumerate(sequence.get("tracks") or []):
        if not isinstance(track, dict):
            continue
        clips = track.get("clips")
        if not isinstance(clips, list):
            continue
        for clip_index, clip in enumerate(clips):
            if isinstance(clip, dict):
                yield track, clip, f"sequence.tracks[{track_index}].clips[{clip_index}]"


def validate_sequence(
    raw_sequence: Any,
    assets: list[dict[str, Any]],
    shots: list[dict[str, Any]],
    *,
    media_exists: MediaExists | None = None,
) -> list[str]:
    # None/缺省代表 v1 旧项目，需要从 selectedClipAssetId 派生；显式空
    # sequence 则是用户有意清空时间线，不能自动把旧选片重新塞回来。
    sequence = normalize_sequence(
        raw_sequence,
        assets,
        shots,
        migrate_legacy=raw_sequence is None,
    )
    errors: list[str] = []

    def add(code: str, path: str, message: str) -> None:
        errors.append(f"{code} {path}: {message}")

    for normalization_error in sequence.get("normalizationErrors") or []:
        add("EDL_NORMALIZATION_INVALID", "sequence", str(normalization_error))
    if not _text(sequence.get("id")):
        add("EDL_SEQUENCE_ID_REQUIRED", "sequence.id", "sequence id 不能为空")
    version = sequence.get("version")
    if isinstance(version, bool) or not isinstance(version, int) or version < 1:
        add("EDL_SEQUENCE_VERSION_INVALID", "sequence.version", "version 必须是正整数")
    fps = _number(sequence.get("fps"))
    if fps is None or fps <= 0 or fps > 120:
        add("EDL_FPS_INVALID", "sequence.fps", "fps 必须是 (0, 120] 内的有限数字")
    tracks = sequence.get("tracks")
    if not isinstance(tracks, list):
        add("EDL_TRACKS_INVALID", "sequence.tracks", "tracks 必须是数组")
        return errors

    assets_by_id = {_text(asset.get("id")): asset for asset in assets if isinstance(asset, dict)}
    shot_ids = {_text(shot.get("id")) for shot in shots if isinstance(shot, dict)}
    track_ids: set[str] = set()
    clip_ids: set[str] = set()

    for track_index, track in enumerate(tracks):
        track_path = f"sequence.tracks[{track_index}]"
        if not isinstance(track, dict):
            add("EDL_TRACK_INVALID", track_path, "track 必须是对象")
            continue
        track_id = _text(track.get("id"))
        if not track_id:
            add("EDL_TRACK_ID_REQUIRED", f"{track_path}.id", "轨道 id 不能为空")
        elif track_id in track_ids:
            add("EDL_TRACK_DUPLICATE", f"{track_path}.id", f"轨道 id 重复：{track_id}")
        else:
            track_ids.add(track_id)
        kind = track.get("kind")
        if kind not in TRACK_KINDS:
            add("EDL_TRACK_KIND_INVALID", f"{track_path}.kind", f"非法轨道类型：{kind}")
        clips = track.get("clips")
        if not isinstance(clips, list):
            add("EDL_TRACK_CLIPS_INVALID", f"{track_path}.clips", "clips 必须是数组")
            continue

        intervals: list[tuple[float, float, str, str]] = []
        for clip_index, clip in enumerate(clips):
            path = f"{track_path}.clips[{clip_index}]"
            if not isinstance(clip, dict):
                add("EDL_CLIP_INVALID", path, "clip 必须是对象")
                continue
            clip_id = _text(clip.get("id"))
            if not clip_id:
                add("EDL_CLIP_ID_REQUIRED", f"{path}.id", "clip id 不能为空")
            elif clip_id in clip_ids:
                add("EDL_CLIP_ID_DUPLICATE", f"{path}.id", f"clip id 重复：{clip_id}")
            else:
                clip_ids.add(clip_id)

            asset_id = _text(clip.get("assetId"))
            asset = assets_by_id.get(asset_id)
            if not asset_id:
                add("EDL_ASSET_REQUIRED", f"{path}.assetId", "assetId 不能为空")
            elif asset is None:
                add("EDL_ASSET_UNKNOWN", f"{path}.assetId", f"未知 asset/媒体缺失：{asset_id}")
            else:
                if "relPath" in asset and not _text(asset.get("relPath")):
                    add("EDL_MEDIA_MISSING", f"{path}.assetId", f"媒体路径缺失：{asset_id}")
                if media_exists is not None and not media_exists(asset):
                    add("EDL_MEDIA_MISSING", f"{path}.assetId", f"媒体文件不存在：{asset_id}")
                if kind == "video" and asset.get("kind") not in {"video", "image"}:
                    add("EDL_TRACK_ASSET_KIND", f"{path}.track", "视频轨只接受 video/image")
                if kind == "audio" and asset.get("kind") != "audio":
                    add("EDL_TRACK_ASSET_KIND", f"{path}.track", "音频轨只接受 audio")

            requested_track = clip.get("track")
            resolved = next((item for item in tracks if _text(item.get("id")) == _text(requested_track)), None)
            if resolved is None:
                same_kind = [item for item in tracks if item.get("kind") == requested_track]
                if len(same_kind) == 1:
                    resolved = same_kind[0]
            if resolved is None:
                add("EDL_TRACK_INVALID", f"{path}.track", f"非法轨道：{requested_track}")
            elif resolved is not track and resolved.get("id") != track.get("id"):
                add("EDL_TRACK_MISMATCH", f"{path}.track", "clip.track 与所在轨道不一致")

            shot_id = _text(clip.get("shotId"))
            if shot_id and shot_id not in shot_ids:
                add("EDL_SHOT_UNKNOWN", f"{path}.shotId", f"指向不存在的镜头：{shot_id}")

            source_in = _number(clip.get("sourceIn"))
            source_out = _number(clip.get("sourceOut"))
            timeline_start = _number(clip.get("timelineStart"))
            duration = _number(clip.get("duration"))
            if source_in is None or source_in < 0:
                add("EDL_SOURCE_IN_INVALID", f"{path}.sourceIn", "必须是大于等于 0 的有限数字")
            if source_out is None or source_out <= 0:
                add("EDL_SOURCE_OUT_INVALID", f"{path}.sourceOut", "必须是大于 0 的有限数字")
            if source_in is not None and source_out is not None and source_out <= source_in:
                add("EDL_SOURCE_RANGE_INVALID", f"{path}.sourceOut", "sourceOut 必须大于 sourceIn")
            media_duration = _asset_duration(asset) if asset else None
            if media_duration is not None:
                if source_out is not None and float(source_out) > float(media_duration) + 1e-6:
                    add("EDL_SOURCE_OUT_OF_BOUNDS", f"{path}.sourceOut", "sourceOut 超出媒体时长")
                if source_in is not None and source_in >= float(media_duration):
                    add("EDL_SOURCE_OUT_OF_BOUNDS", f"{path}.sourceIn", "sourceIn 超出媒体时长")
            if timeline_start is None or timeline_start < 0:
                add("EDL_TIMELINE_START_INVALID", f"{path}.timelineStart", "必须是大于等于 0 的有限数字")
            if duration is None:
                add("EDL_DURATION_INVALID", f"{path}.duration", "必须是有限数字")
            elif duration < 0:
                add("EDL_DURATION_NEGATIVE", f"{path}.duration", f"duration 不能为负：{duration}")
            elif duration == 0:
                add("EDL_DURATION_ZERO", f"{path}.duration", "duration 必须大于 0")
            if source_in is not None and source_out is not None and duration is not None and duration >= 0:
                expected = float(source_out) - float(source_in)
                if abs(expected - float(duration)) > 1e-5:
                    add("EDL_DURATION_MISMATCH", f"{path}.duration", "duration 必须等于 sourceOut-sourceIn（不支持变速）")
            if not isinstance(clip.get("enabled"), bool):
                add("EDL_ENABLED_INVALID", f"{path}.enabled", "enabled 必须是布尔值")
            if not isinstance(clip.get("muted"), bool):
                add("EDL_MUTED_INVALID", f"{path}.muted", "muted 必须是布尔值")
            volume = _number(clip.get("volume"))
            if volume is None or volume < 0 or volume > 1:
                add("EDL_VOLUME_INVALID", f"{path}.volume", "volume 必须是 0..1 的有限数字")
            if "transition" in clip and clip.get("transition") is not None:
                transition = clip["transition"]
                transition_type = transition.get("type") if isinstance(transition, dict) else transition
                if transition_type not in TRANSITION_TYPES:
                    add("EDL_TRANSITION_INVALID", f"{path}.transition", f"不支持的转场：{transition_type}")
                if isinstance(transition, dict) and "duration" in transition:
                    transition_duration = _number(transition.get("duration"))
                    if transition_duration is None or transition_duration < 0:
                        add("EDL_TRANSITION_INVALID", f"{path}.transition.duration", "转场时长必须是非负有限数字")

            if clip.get("enabled") is False:
                continue
            if timeline_start is not None and duration is not None and duration > 0:
                intervals.append(
                    (
                        float(timeline_start),
                        float(timeline_start) + float(duration),
                        clip_id or f"#{clip_index}",
                        path,
                    )
                )

        intervals.sort(key=lambda item: (item[0], item[1]))
        active: list[tuple[float, float, str, str]] = []
        for current in intervals:
            active = [previous for previous in active if previous[1] > current[0] + 1e-6]
            if active:
                previous = max(active, key=lambda item: item[1])
                add(
                    "EDL_CLIP_OVERLAP",
                    f"{current[3]}.timelineStart",
                    f"轨道 {track_id or track_index} 上 {current[2]} 与 {previous[2]} 重叠",
                )
            active.append(current)
    return errors


def normalize_project_sequence(project: dict[str, Any]) -> dict[str, Any]:
    """保存/读取迁移：v1 派生 EDL，edl 仅作为只读兼容别名。"""
    assets = [asset for asset in project.get("assets") or [] if isinstance(asset, dict)]
    shots = [shot for shot in project.get("shots") or [] if isinstance(shot, dict)]
    raw = project["sequence"] if "sequence" in project else project.get("edl")
    sequence = normalize_sequence(raw, assets, shots)
    project["sequence"] = sequence
    project.pop("edl", None)
    return sequence
