"""Canonical Studio sequence → ffmpeg render jobs (Task 11).

只消费 ``sequence.tracks[].clips[]``。主视频轨按 timelineStart 排列，空隙
补黑场；视频原声与额外 audio 轨按时间混合。成功探测并核对时长/尺寸后，
调用方才登记 ``ready`` 资产。失败只写 render job，不登记 ready 资产。
"""

from __future__ import annotations

import asyncio
import hashlib
import json
import logging
import math
import os
import re
import shutil
import subprocess
import tempfile
import time
import uuid
from pathlib import Path
from typing import Any, Protocol

from opensquilla.gateway import studio_edl

MAX_CLIPS = 60
MAX_TOTAL_SEC = 300.0
MAX_OUTPUT_WIDTH = 1920
MAX_OUTPUT_HEIGHT = 1080
DEFAULT_OUTPUT_WIDTH = 1280
DEFAULT_OUTPUT_HEIGHT = 720
DEFAULT_FPS = 24.0
AUDIO_SAMPLE_RATE = 48000
AUDIO_CHANNELS = 2
RENDER_TIMEOUT_SEC = 300
FFPROBE_TIMEOUT_SEC = 20


class RenderError(Exception):
    def __init__(
        self,
        code: str,
        message: str,
        *,
        status: int = 500,
        errors: list[str] | None = None,
        current_revision: int | None = None,
        process: dict[str, Any] | None = None,
    ) -> None:
        super().__init__(message)
        self.code = code
        self.message = message
        self.status = status
        self.errors = errors or []
        self.current_revision = current_revision
        self.process = process


class Store(Protocol):
    projects: Path

    def load(self, project_id: str, *, normalize_edl: bool = True) -> dict[str, Any]: ...

    def save(self, project: dict[str, Any]) -> dict[str, Any]: ...

    def asset_path(self, project_id: str, asset: dict[str, Any]) -> Path: ...

    def lock(self, project_id: str) -> asyncio.Lock: ...


def _new_id(prefix: str) -> str:
    return f"{prefix}_{uuid.uuid4().hex[:10]}"


def _now_iso() -> str:
    return time.strftime("%Y-%m-%dT%H:%M:%S%z")


def _number(value: Any) -> float | None:
    if isinstance(value, bool) or not isinstance(value, (int, float)):
        return None
    number = float(value)
    return number if math.isfinite(number) else None


def _sha256_file(path: Path) -> str:
    digest = hashlib.sha256()
    with path.open("rb") as handle:
        for chunk in iter(lambda: handle.read(1024 * 1024), b""):
            digest.update(chunk)
    return digest.hexdigest()


_CANONICAL_FLOAT_FIELDS = {
    "fps",
    "index",
    "sourceIn",
    "sourceOut",
    "timelineStart",
    "duration",
    "volume",
}


def _canonical_value(key: str, value: Any) -> Any:
    """统一 JSON 数字拼写；非法值原样保留，交给 EDL 校验拒绝。"""
    if key not in _CANONICAL_FLOAT_FIELDS:
        return value
    number = _number(value)
    return number if number is not None else value


def canonical_sequence(sequence: dict[str, Any]) -> dict[str, Any]:
    """只纳入影响画面/声音的字段，忽略 UI 临时字段。"""
    tracks: list[dict[str, Any]] = []
    for track in sequence.get("tracks") or []:
        if not isinstance(track, dict):
            continue
        clips = []
        for clip in track.get("clips") or []:
            if isinstance(clip, dict):
                clips.append(
                    {
                        key: _canonical_value(key, clip.get(key))
                        for key in (
                            "id",
                            "assetId",
                            "shotId",
                            "track",
                            "sourceIn",
                            "sourceOut",
                            "timelineStart",
                            "duration",
                            "enabled",
                            "volume",
                            "muted",
                            "transition",
                        )
                    }
                )
        tracks.append(
            {
                "id": track.get("id"),
                "kind": track.get("kind"),
                "index": _canonical_value("index", track.get("index")),
                "clips": clips,
            }
        )
    return {
        "id": sequence.get("id"),
        "version": sequence.get("version"),
        "fps": _canonical_value("fps", sequence.get("fps")),
        "timeUnit": "seconds",
        "tracks": tracks,
    }


def edl_hash(sequence: dict[str, Any]) -> str:
    payload = json.dumps(
        canonical_sequence(sequence), ensure_ascii=False, sort_keys=True, separators=(",", ":")
    ).encode("utf-8")
    return hashlib.sha256(payload).hexdigest()


def duration_tolerance(fps: float) -> tuple[float, str]:
    frame_tolerance = max(3.0 / max(fps, 1.0), 0.08)
    audio_frame = 1024.0 / AUDIO_SAMPLE_RATE
    reason = (
        f"3 个输出视频帧（下限 0.08s，当前 {frame_tolerance:.3f}s）+ "
        f"1 个 AAC 帧（{audio_frame:.3f}s）；容器封装余量含在 0.08s 下限内"
    )
    return round(frame_tolerance + audio_frame, 6), reason


def _output_profile(body: dict[str, Any], sequence: dict[str, Any]) -> dict[str, Any]:
    width, height = (
        body.get("width", DEFAULT_OUTPUT_WIDTH),
        body.get("height", DEFAULT_OUTPUT_HEIGHT),
    )
    if any(isinstance(v, bool) or not isinstance(v, int) for v in (width, height)):
        raise RenderError("RENDER_PROFILE_INVALID", "width/height 必须是整数", status=400)
    if width < 16 or height < 16 or width % 2 or height % 2:
        raise RenderError("RENDER_PROFILE_INVALID", "width/height 必须是 ≥16 的偶数", status=400)
    if width > MAX_OUTPUT_WIDTH or height > MAX_OUTPUT_HEIGHT:
        raise RenderError(
            "RENDER_PROFILE_LIMIT",
            f"输出不能超过 {MAX_OUTPUT_WIDTH}x{MAX_OUTPUT_HEIGHT}",
            status=400,
        )
    requested_fps = _number(sequence.get("fps")) or DEFAULT_FPS
    if requested_fps < 1 or requested_fps > 120:
        raise RenderError("RENDER_FPS_INVALID", "sequence.fps 必须在 [1,120]", status=400)
    fps = min(requested_fps, 60.0)
    return {
        "width": width,
        "height": height,
        "fps": fps,
        "requestedFps": requested_fps,
        "pixelFormat": "yuv420p",
        "videoCodec": "h264",
        "videoEncoder": "libx264",
        "audioCodec": "aac",
        "audioEncoder": "aac",
        "audioSampleRate": AUDIO_SAMPLE_RATE,
        "audioChannels": AUDIO_CHANNELS,
        "fpsPolicy": "constant fps; sequence fps above 60 is capped and recorded",
    }


def build_plan(
    project: dict[str, Any], raw_sequence: Any, body: dict[str, Any], *, asset_path: Any
) -> dict[str, Any]:
    assets = [a for a in project.get("assets") or [] if isinstance(a, dict)]
    shots = [s for s in project.get("shots") or [] if isinstance(s, dict)]

    def media_exists(asset: dict[str, Any]) -> bool:
        try:
            return Path(asset_path(asset)).is_file()
        except Exception:  # noqa: BLE001 - 非法路径由 EDL 校验转成字段错误
            return False

    errors = studio_edl.validate_sequence(raw_sequence, assets, shots, media_exists=media_exists)
    sequence = studio_edl.normalize_sequence(
        raw_sequence, assets, shots, migrate_legacy=raw_sequence is None
    )
    # asset.durationSec 常来自上游或旧版两位小数探测，不能作为媒体边界的最终
    # 真相。启用片段的 sourceIn/out 越界改由 ffprobe 实测 + 帧/AAC 容差裁决；
    # 禁用片段不参与渲染，仍保留 Task10 的完整校验。
    enabled_paths = {
        path
        for _track, clip, path in studio_edl.all_clips(sequence)
        if clip.get("enabled") is not False
    }
    errors = [
        error
        for error in errors
        if not (
            error.startswith("EDL_SOURCE_OUT_OF_BOUNDS ")
            and any(
                f" {path}.sourceOut:" in error or f" {path}.sourceIn:" in error
                for path in enabled_paths
            )
        )
    ]
    if errors:
        first_code = errors[0].split(" ", 1)[0] if errors else "EDL_INVALID"
        status = 404 if first_code in {"EDL_MEDIA_MISSING", "EDL_ASSET_UNKNOWN"} else 400
        raise RenderError(
            first_code, "sequence 校验未通过，未启动 ffmpeg", status=status, errors=errors
        )
    tracks = [t for t in sequence.get("tracks") or [] if isinstance(t, dict)]
    all_clips = list(studio_edl.all_clips(sequence))
    if len(all_clips) > MAX_CLIPS:
        raise RenderError("RENDER_CLIP_LIMIT", f"单次最多 {MAX_CLIPS} 个片段（含禁用）", status=400)

    video_tracks = sorted(
        [t for t in tracks if t.get("kind") == "video"],
        key=lambda t: (_number(t.get("index")) or 0.0, str(t.get("id") or "")),
    )
    if not video_tracks:
        raise RenderError("RENDER_EMPTY", "没有视频轨，无法导出", status=400)
    primary = video_tracks[0]
    extra = [
        str(t.get("id") or "")
        for t in video_tracks[1:]
        if any(c.get("enabled") is not False for c in t.get("clips") or [] if isinstance(c, dict))
    ]
    if extra:
        raise RenderError(
            "RENDER_UNSUPPORTED_VIDEO_TRACK",
            f"只渲染主视频轨；其他启用视频轨：{', '.join(extra)}",
            status=400,
        )

    assets_by_id = {str(a.get("id") or ""): a for a in assets}
    sources: dict[str, dict[str, Any]] = {}

    def add_source(clip: dict[str, Any]) -> dict[str, Any]:
        asset_id = str(clip.get("assetId") or "")
        asset = assets_by_id.get(asset_id)
        if asset is None:
            raise RenderError("EDL_ASSET_UNKNOWN", f"未知资产：{asset_id}", status=400)
        if asset_id not in sources:
            try:
                path = Path(asset_path(asset))
            except Exception as exc:  # noqa: BLE001
                raise RenderError(
                    "RENDER_MEDIA_PATH_INVALID", f"资产路径非法：{asset_id}", status=400
                ) from exc
            if not path.is_file():
                raise RenderError("RENDER_MEDIA_MISSING", f"媒体文件缺失：{asset_id}", status=404)
            stat = path.stat()
            # 不信项目 JSON 里的旧 SHA：源文件被外部替换后，renderHash 必须变化，
            # 否则幂等会把旧成片错误地复用给新内容。
            source_sha = _sha256_file(path)
            sources[asset_id] = {
                "asset": asset,
                "path": path,
                "sha256": source_sha,
                "bytes": stat.st_size,
                "declaredSha256": str(asset.get("sha256") or ""),
            }
        return sources[asset_id]

    def check_transition(clip: dict[str, Any]) -> None:
        transition = clip.get("transition")
        kind = transition.get("type") if isinstance(transition, dict) else transition
        if kind not in (None, "", "cut", "none"):
            raise RenderError(
                "RENDER_TRANSITION_UNSUPPORTED",
                f"片段 {clip.get('id')} 的转场 {kind!r} 尚未实现，不会静默当作 cut",
                status=400,
            )

    video_items: list[dict[str, Any]] = []
    for index, clip in enumerate(primary.get("clips") or []):
        if not isinstance(clip, dict) or clip.get("enabled") is False:
            continue
        check_transition(clip)
        video_items.append(
            {
                "clip": clip,
                "source": add_source(clip),
                "start": float(clip["timelineStart"]),
                "duration": float(clip["duration"]),
                "index": index,
            }
        )
    if not video_items:
        raise RenderError("RENDER_EMPTY", "主视频轨没有启用片段", status=400)
    video_items.sort(key=lambda item: (item["start"], item["index"]))
    cursor = 0.0
    for item in video_items:
        if item["start"] + 1e-5 < cursor:
            raise RenderError(
                "RENDER_CLIP_OVERLAP", f"主视频轨片段重叠：{item['clip'].get('id')}", status=400
            )
        cursor = item["start"] + item["duration"]

    audio_items: list[dict[str, Any]] = []
    for track in tracks:
        if track.get("kind") != "audio":
            continue
        for index, clip in enumerate(track.get("clips") or []):
            if not isinstance(clip, dict) or clip.get("enabled") is False:
                continue
            check_transition(clip)
            audio_items.append(
                {
                    "clip": clip,
                    "source": add_source(clip),
                    "start": float(clip["timelineStart"]),
                    "duration": float(clip["duration"]),
                    "index": index,
                }
            )
    audio_items.extend({**item, "fromVideo": True} for item in video_items)

    expected = max(
        [item["start"] + item["duration"] for item in [*video_items, *audio_items]], default=cursor
    )
    if expected <= 0:
        raise RenderError("RENDER_EMPTY", "序列总时长必须大于 0", status=400)
    if expected > MAX_TOTAL_SEC + 1e-6:
        raise RenderError(
            "RENDER_DURATION_LIMIT",
            f"序列总时长 {expected:.3f}s 超过 {MAX_TOTAL_SEC:.0f}s",
            status=400,
        )

    profile = _output_profile(body, sequence)
    tolerance, reason = duration_tolerance(float(profile["fps"]))
    edl_digest = edl_hash(sequence)
    source_fingerprint = [
        {
            "assetId": asset_id,
            "sha256": sources[asset_id]["sha256"],
            "bytes": sources[asset_id]["bytes"],
        }
        for asset_id in sorted(sources)
    ]
    render_digest = hashlib.sha256(
        json.dumps(
            {"edlHash": edl_digest, "profile": profile, "sources": source_fingerprint},
            sort_keys=True,
            separators=(",", ":"),
        ).encode("utf-8")
    ).hexdigest()

    shot_ids, source_ids, clip_ids = [], [], []
    for item in [*video_items, *audio_items]:
        clip = item["clip"]
        shot_id, asset_id = str(clip.get("shotId") or ""), str(clip.get("assetId") or "")
        if shot_id and shot_id not in shot_ids:
            shot_ids.append(shot_id)
        if asset_id not in source_ids:
            source_ids.append(asset_id)
        clip_id = str(clip.get("id") or "")
        if clip_id and clip_id not in clip_ids:
            clip_ids.append(clip_id)
    return {
        "sequence": canonical_sequence(sequence),
        "edlHash": edl_digest,
        "renderHash": render_digest,
        "profile": profile,
        "expectedDurationSec": round(expected, 6),
        "durationToleranceSec": tolerance,
        "durationToleranceReason": reason,
        "videoItems": video_items,
        "audioItems": audio_items,
        "sources": sources,
        "shotIds": shot_ids,
        "sourceAssetIds": source_ids,
        "clipIds": clip_ids,
    }


def _tool(name: str) -> str:
    path = shutil.which(name)
    if not path:
        code = "RENDER_FFPROBE_UNAVAILABLE" if name == "ffprobe" else "RENDER_FFMPEG_UNAVAILABLE"
        raise RenderError(code, f"{name} 不可用，无法真实渲染/核验", status=500)
    return path


def run_ffmpeg(command: list[str], *, timeout: float) -> subprocess.CompletedProcess[str]:
    """可替换的进程边界；测试可注入非零退出/超时，生产直接执行 ffmpeg。"""
    try:
        return subprocess.run(
            command,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
            check=False,
        )
    except subprocess.TimeoutExpired as exc:
        raise RenderError(
            "RENDER_TIMEOUT",
            f"ffmpeg 超过 {timeout:g}s，已终止且未登记资产",
            status=504,
            process={
                "tool": "ffmpeg",
                "returnCode": None,
                "timedOut": True,
                "timeoutSec": timeout,
            },
        ) from exc
    except FileNotFoundError as exc:
        raise RenderError(
            "RENDER_FFMPEG_UNAVAILABLE", "ffmpeg 可执行文件不存在", status=500
        ) from exc
    except OSError as exc:
        raise RenderError(
            "RENDER_PROCESS_ERROR", f"无法启动 ffmpeg：{type(exc).__name__}", status=500
        ) from exc


def _rational(value: Any) -> float | None:
    text = str(value or "")
    if "/" in text:
        numerator, denominator = text.split("/", 1)
        try:
            denominator_value = float(denominator)
            return float(numerator) / denominator_value if denominator_value else None
        except ValueError:
            return None
    try:
        return float(text) if text else None
    except ValueError:
        return None


def probe_media(path: Path, *, timeout: int = FFPROBE_TIMEOUT_SEC) -> dict[str, Any]:
    exe = _tool("ffprobe")
    try:
        proc = subprocess.run(
            [exe, "-v", "error", "-show_streams", "-show_format", "-of", "json", str(path)],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout,
            check=False,
        )
    except subprocess.TimeoutExpired as exc:
        raise RenderError("RENDER_PROBE_TIMEOUT", f"ffprobe 超时：{path.name}", status=504) from exc
    except OSError as exc:
        raise RenderError(
            "RENDER_PROBE_FAILED", f"ffprobe 启动失败：{type(exc).__name__}", status=500
        ) from exc
    if proc.returncode != 0:
        # ffprobe 会把输入绝对路径原样写进 stderr。按具体路径脱敏，不能把
        # 本机目录、其他项目名或用户文件名持久化进项目/API。
        detail = (proc.stderr or proc.stdout or "").strip()[-500:]
        for value in {str(path), path.as_posix(), path.name}:
            if value:
                detail = detail.replace(value, "<media>")
        raise RenderError(
            "RENDER_MEDIA_INVALID",
            f"媒体无法探测/解码：{path.name}" + (f"：{detail}" if detail else ""),
            status=422,
        )
    try:
        payload = json.loads(proc.stdout or "{}")
    except json.JSONDecodeError as exc:
        raise RenderError(
            "RENDER_PROBE_INVALID", f"ffprobe 返回非法 JSON：{path.name}", status=500
        ) from exc
    streams = [s for s in payload.get("streams") or [] if isinstance(s, dict)]
    video = next((s for s in streams if s.get("codec_type") == "video"), None)
    audio = next((s for s in streams if s.get("codec_type") == "audio"), None)

    def probe_number(value: Any) -> float | None:
        # ffprobe 的 duration 是 JSON 字符串；EDL 数值仍走严格的 _number。
        try:
            number = float(value)
        except (TypeError, ValueError):
            return None
        return number if math.isfinite(number) else None

    fmt = payload.get("format") if isinstance(payload.get("format"), dict) else {}
    duration = probe_number(fmt.get("duration"))
    if duration is None and video:
        duration = probe_number(video.get("duration"))
    if duration is None and audio:
        duration = probe_number(audio.get("duration"))
    avg_fps, real_fps = (
        _rational((video or {}).get("avg_frame_rate")),
        _rational((video or {}).get("r_frame_rate")),
    )
    vfr = bool(avg_fps and real_fps and abs(avg_fps - real_fps) > max(1.0, real_fps * 0.02))
    return {
        "probed": True,
        "durationSec": duration,
        "width": int(video["width"]) if video and video.get("width") else None,
        "height": int(video["height"]) if video and video.get("height") else None,
        "videoCodec": (video or {}).get("codec_name"),
        "pixelFormat": (video or {}).get("pix_fmt"),
        "hasVideo": video is not None,
        "hasAudio": audio is not None,
        "audioCodec": (audio or {}).get("codec_name"),
        "sampleRate": int(audio["sample_rate"]) if audio and audio.get("sample_rate") else None,
        "channels": int(audio["channels"]) if audio and audio.get("channels") else None,
        "avgFrameRate": avg_fps,
        "realFrameRate": real_fps,
        "variableFrameRateSuspected": vfr,
    }


def _validate_sources(plan: dict[str, Any], probes: dict[str, dict[str, Any]]) -> None:
    tolerance = float(plan["durationToleranceSec"])
    for asset_id, source in plan["sources"].items():
        kind = source["asset"].get("kind")
        probe = probes[asset_id]
        if kind != "audio" and not probe.get("hasVideo"):
            raise RenderError(
                "RENDER_VIDEO_STREAM_MISSING", f"资产没有视频流：{asset_id}", status=422
            )
        if kind == "audio" and not probe.get("hasAudio"):
            raise RenderError(
                "RENDER_AUDIO_STREAM_MISSING", f"音频资产没有音轨：{asset_id}", status=422
            )
        if kind == "video" and probe.get("variableFrameRateSuspected"):
            raise RenderError(
                "RENDER_VFR_UNSUPPORTED", f"资产 {asset_id} 疑似 VFR；请先转 CFR", status=422
            )
        duration = probe.get("durationSec")
        if kind != "image" and (duration is None or duration <= 0):
            raise RenderError(
                "RENDER_DURATION_UNREADABLE", f"无法读取有效时长：{asset_id}", status=422
            )

    for item in [*plan["videoItems"], *plan["audioItems"]]:
        clip, asset_id = item["clip"], str(item["clip"]["assetId"])
        kind = item["source"]["asset"].get("kind")
        probe, duration = probes[asset_id], probes[asset_id].get("durationSec")
        if kind != "image":
            if (
                float(clip["sourceIn"]) >= float(duration)
                or float(clip["sourceOut"]) > float(duration) + tolerance
            ):
                raise RenderError(
                    "RENDER_SOURCE_DURATION",
                    f"片段 {clip.get('id')} 裁剪区间超出实测时长 {duration:.3f}s"
                    f"（容差 {tolerance:.3f}s）",
                    status=422,
                )
        if item in plan["videoItems"] and kind == "video" and not probe.get("hasAudio"):
            if not clip.get("muted") and float(clip.get("volume") or 0) > 0:
                raise RenderError(
                    "RENDER_AUDIO_STREAM_MISSING",
                    f"有声片段 {clip.get('id')} 的源视频缺少音轨；请静音后重试",
                    status=422,
                )


def _sec(value: float) -> str:
    return f"{value:.6f}"


def _build_command(plan: dict[str, Any], output: Path) -> list[str]:
    profile = plan["profile"]
    width, height, fps = int(profile["width"]), int(profile["height"]), float(profile["fps"])
    rate = AUDIO_SAMPLE_RATE
    input_index = {asset_id: i for i, asset_id in enumerate(plan["sources"])}
    command = ["ffmpeg", "-nostdin", "-hide_banner", "-loglevel", "error", "-y"]
    for source in plan["sources"].values():
        if source["asset"].get("kind") == "image":
            command.extend(["-loop", "1", "-framerate", _sec(fps)])
        command.extend(["-i", str(source["path"])])

    filters, video_labels = [], []
    segment = 0

    def gap(duration: float) -> None:
        nonlocal segment
        label = f"vg{segment}"
        filters.append(
            f"color=c=black:s={width}x{height}:r={_sec(fps)}:d={_sec(duration)},"
            f"format=yuv420p,setsar=1[{label}]"
        )
        video_labels.append(f"[{label}]")
        segment += 1

    cursor = 0.0
    for item in plan["videoItems"]:
        start, duration = float(item["start"]), float(item["duration"])
        if start > cursor + 1e-5:
            gap(start - cursor)
        clip = item["clip"]
        label = f"v{segment}"
        filters.append(
            f"[{input_index[str(clip['assetId'])]}:v:0]"
            f"trim=start={_sec(float(clip['sourceIn']))}:end={_sec(float(clip['sourceOut']))},"
            "setpts=PTS-STARTPTS,"
            f"scale={width}:{height}:force_original_aspect_ratio=decrease,"
            f"pad={width}:{height}:(ow-iw)/2:(oh-ih)/2,fps={_sec(fps)},setsar=1,format=yuv420p[{label}]"
        )
        video_labels.append(f"[{label}]")
        segment += 1
        cursor = start + duration

    total = float(plan["expectedDurationSec"])
    if total > cursor + 1e-5:
        gap(total - cursor)
    filters.append("".join(video_labels) + f"concat=n={len(video_labels)}:v=1:a=0[vout]")

    audio_labels, audio_index = [], 0
    for item in plan["audioItems"]:
        clip = item["clip"]
        asset_id = str(clip["assetId"])
        if not plan["probes"][asset_id].get("hasAudio"):
            continue
        volume = 0.0 if clip.get("muted") else float(clip.get("volume") or 0.0)
        label = f"a{audio_index}"
        delay_ms = max(0, round(float(item["start"]) * 1000))
        filters.append(
            f"[{input_index[asset_id]}:a:0]"
            f"atrim=start={_sec(float(clip['sourceIn']))}:end={_sec(float(clip['sourceOut']))},"
            f"asetpts=PTS-STARTPTS,volume={_sec(volume)},aresample={rate},"
            f"aformat=sample_fmts=fltp:channel_layouts=stereo,adelay={delay_ms}:all=1[{label}]"
        )
        audio_labels.append(f"[{label}]")
        audio_index += 1
    filters.append(
        f"anullsrc=r={rate}:cl=stereo,atrim=duration={_sec(total)},asetpts=PTS-STARTPTS[abase]"
    )
    filters.append(
        "[abase]"
        + "".join(audio_labels)
        + f"amix=inputs={1 + len(audio_labels)}:duration=first:normalize=0,"
        f"atrim=duration={_sec(total)},asetpts=PTS-STARTPTS[aout]"
    )
    command.extend(
        [
            "-filter_complex",
            ";".join(filters),
            "-map",
            "[vout]",
            "-map",
            "[aout]",
            "-t",
            _sec(total),
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "20",
            "-pix_fmt",
            "yuv420p",
            "-r",
            _sec(fps),
            "-c:a",
            "aac",
            "-b:a",
            "128k",
            "-ar",
            str(rate),
            "-ac",
            str(AUDIO_CHANNELS),
            "-movflags",
            "+faststart",
            str(output),
        ]
    )
    return command


def _sanitize_stderr(text: str, plan: dict[str, Any], output: Path) -> str:
    clean = str(text or "")
    for source in plan["sources"].values():
        path = Path(source["path"])
        for value in (str(path), path.as_posix(), path.name):
            clean = clean.replace(value, f"<asset:{source['asset'].get('id')}>")
    for value in (str(output), output.as_posix(), output.name):
        clean = clean.replace(value, "<output>")
    return clean[-800:]


def execute_render(plan: dict[str, Any], work_dir: Path, target: Path) -> dict[str, Any]:
    _tool("ffmpeg")
    probes = {asset_id: probe_media(source["path"]) for asset_id, source in plan["sources"].items()}
    plan["probes"] = probes
    _validate_sources(plan, probes)
    work_dir.mkdir(parents=True, exist_ok=True)
    part = work_dir / "render.mp4"
    command = _build_command(plan, part)
    runner = run_ffmpeg
    try:
        proc = runner(command, timeout=RENDER_TIMEOUT_SEC)
    except subprocess.TimeoutExpired as exc:
        raise RenderError(
            "RENDER_TIMEOUT",
            f"ffmpeg 超过 {RENDER_TIMEOUT_SEC}s，未登记资产",
            status=504,
            process={
                "tool": "ffmpeg",
                "returnCode": None,
                "timedOut": True,
                "timeoutSec": RENDER_TIMEOUT_SEC,
            },
        ) from exc
    if proc.returncode != 0:
        detail = _sanitize_stderr(proc.stderr or proc.stdout or "", plan, part).strip()
        raise RenderError(
            "RENDER_FFMPEG_FAILED",
            f"ffmpeg 退出码 {proc.returncode}" + (f"：{detail}" if detail else ""),
            status=500,
            process={
                "tool": "ffmpeg",
                "returnCode": int(proc.returncode),
                "timedOut": False,
                "timeoutSec": RENDER_TIMEOUT_SEC,
            },
        )
    if not part.is_file() or part.stat().st_size <= 0:
        raise RenderError("RENDER_OUTPUT_EMPTY", "ffmpeg 返回 0 但未生成非空文件", status=500)

    output_probe = probe_media(part)
    if not output_probe.get("hasVideo") or not output_probe.get("hasAudio"):
        raise RenderError("RENDER_OUTPUT_STREAMS", "输出缺少视频或音频流，未登记资产", status=500)
    actual = output_probe.get("durationSec")
    expected, tolerance = float(plan["expectedDurationSec"]), float(plan["durationToleranceSec"])
    if actual is None or abs(float(actual) - expected) > tolerance:
        raise RenderError(
            "RENDER_DURATION_MISMATCH",
            f"输出时长 {actual}s 与 EDL {expected:.3f}s 不一致"
            f"（容差 {tolerance:.3f}s），未登记资产",
            status=500,
        )
    profile = plan["profile"]
    if (
        output_probe.get("width") != profile["width"]
        or output_probe.get("height") != profile["height"]
        or output_probe.get("pixelFormat") != profile["pixelFormat"]
        or output_probe.get("videoCodec") != profile["videoCodec"]
        or output_probe.get("audioCodec") != profile["audioCodec"]
        or output_probe.get("sampleRate") != profile["audioSampleRate"]
        or output_probe.get("channels") != profile["audioChannels"]
    ):
        raise RenderError(
            "RENDER_OUTPUT_PROFILE",
            "输出流参数与登记 profile 不一致，未登记资产："
            f"请求 {profile['width']}x{profile['height']}/"
            f"{profile['pixelFormat']}/{profile['videoCodec']}"
            f"({profile['videoEncoder']})+"
            f"{profile['audioCodec']}({profile['audioEncoder']})/"
            f"{profile['audioSampleRate']}Hz/"
            f"{profile['audioChannels']}ch；实测 "
            f"{output_probe.get('width')}x{output_probe.get('height')}/"
            f"{output_probe.get('pixelFormat')}/{output_probe.get('videoCodec')}+"
            f"{output_probe.get('audioCodec')}/{output_probe.get('sampleRate')}Hz/"
            f"{output_probe.get('channels')}ch",
            status=500,
        )
    output_fps = output_probe.get("avgFrameRate")
    if output_fps is None or abs(float(output_fps) - float(profile["fps"])) > max(
        0.1, float(profile["fps"]) * 0.01
    ):
        raise RenderError(
            "RENDER_OUTPUT_PROFILE",
            f"输出帧率 {output_fps} 与 profile {profile['fps']} 不一致，未登记资产",
            status=500,
        )

    target.parent.mkdir(parents=True, exist_ok=True)
    os.replace(part, target)
    size = target.stat().st_size
    return {
        "bytes": size,
        "sha256": _sha256_file(target),
        "durationSec": round(float(actual), 6),
        "probe": output_probe,
        "ffmpeg": {
            "returnCode": int(proc.returncode),
            "timeoutSec": RENDER_TIMEOUT_SEC,
            "profile": profile,
        },
    }


def find_render_job(project: dict[str, Any], render_id: str) -> dict[str, Any] | None:
    return next(
        (
            j
            for j in reversed(project.get("renderJobs") or [])
            if isinstance(j, dict) and j.get("id") == render_id
        ),
        None,
    )


def _artifact_problem(
    store: Store, project_id: str, project: dict[str, Any], job: dict[str, Any]
) -> str | None:
    """成功任务只有在登记资产和字节仍可按 SHA 复核时才允许幂等复用。"""
    if job.get("status") != "succeeded":
        return None
    asset_id = str(job.get("assetId") or "")
    asset = next(
        (a for a in project.get("assets") or [] if isinstance(a, dict) and a.get("id") == asset_id),
        None,
    )
    if asset is None:
        return "RENDER_ARTIFACT_MISSING"
    try:
        path = store.asset_path(project_id, asset)
    except Exception:  # noqa: BLE001 - 任何非法 relPath 都按不可用产物处理
        return "RENDER_ARTIFACT_PATH_INVALID"
    if not path.is_file():
        return "RENDER_ARTIFACT_MISSING"
    try:
        size = path.stat().st_size
        expected_size = job.get("bytes")
        try:
            size_mismatch = expected_size is not None and size != int(expected_size)
        except (TypeError, ValueError):
            size_mismatch = True
        if size_mismatch:
            return "RENDER_ARTIFACT_HASH_MISMATCH"
        expected_sha = str(job.get("sha256") or asset.get("sha256") or "")
        if not expected_sha or _sha256_file(path) != expected_sha:
            return "RENDER_ARTIFACT_HASH_MISMATCH"
    except OSError:
        return "RENDER_ARTIFACT_MISSING"
    return None


def _mark_artifact_invalid(
    project: dict[str, Any], job: dict[str, Any], code: str
) -> None:
    job["artifactStatus"] = "missing" if code == "RENDER_ARTIFACT_MISSING" else "invalid"
    job["artifactInvalidReason"] = code
    job["artifactInvalidatedAt"] = _now_iso()
    job["updatedAt"] = _now_iso()
    asset_id = str(job.get("assetId") or "")
    asset = next(
        (a for a in project.get("assets") or [] if isinstance(a, dict) and a.get("id") == asset_id),
        None,
    )
    if asset is not None:
        # 保留历史 sha/bytes 作为当初成功的证据，但当前文件不得再显示 ready。
        asset["status"] = "unverified"
        asset["invalidReason"] = code
        asset["invalidatedAt"] = job["artifactInvalidatedAt"]


class SequenceRenderService:
    def __init__(self, store: Store) -> None:
        self.store = store
        self._tasks: set[asyncio.Task[Any]] = set()
        self._slots = asyncio.Semaphore(2)

    @staticmethod
    def _validate_project_id(project_id: str) -> None:
        if not re.fullmatch(r"st_[0-9a-f]{6,32}", project_id or ""):
            raise RenderError("PROJECT_ID_INVALID", "projectId 非法", status=400)

    def _bump_save(self, project: dict[str, Any]) -> None:
        project["revision"] = int(project.get("revision") or 0) + 1
        self.store.save(project)

    async def start(self, project_id: str, body: dict[str, Any]) -> tuple[dict[str, Any], bool]:
        self._validate_project_id(project_id)
        async with self.store.lock(project_id):
            try:
                project = self.store.load(project_id)
            except FileNotFoundError as exc:
                raise RenderError("PROJECT_MISSING", "项目不存在", status=404) from exc
            except ValueError as exc:
                raise RenderError("PROJECT_ID_INVALID", "projectId 非法", status=400) from exc
            raw_sequence = body["sequence"] if "sequence" in body else project.get("sequence")
            plan = await asyncio.to_thread(
                build_plan,
                project,
                raw_sequence,
                body,
                asset_path=lambda a: self.store.asset_path(project_id, a),
            )
            raw_key = body.get("idempotencyKey")
            if raw_key is not None and not isinstance(raw_key, str):
                raise RenderError(
                    "RENDER_IDEMPOTENCY_KEY_INVALID",
                    "idempotencyKey 必须是 ≤128 字符的字符串",
                    status=400,
                )
            key = (raw_key or "").strip()
            if len(key) > 128:
                raise RenderError(
                    "RENDER_IDEMPOTENCY_KEY_INVALID",
                    "idempotencyKey 不能超过 128 字符",
                    status=400,
                )
            jobs = [j for j in project.get("renderJobs") or [] if isinstance(j, dict)]
            artifact_invalidated = False

            async def reusable(job: dict[str, Any]) -> bool:
                nonlocal artifact_invalidated
                problem = await asyncio.to_thread(
                    _artifact_problem, self.store, project_id, project, job
                )
                if problem is None:
                    return True
                _mark_artifact_invalid(project, job, problem)
                artifact_invalidated = True
                return False

            if key:
                keyed = next((j for j in reversed(jobs) if j.get("idempotencyKey") == key), None)
                if keyed and keyed.get("renderHash") != plan["renderHash"]:
                    raise RenderError(
                        "IDEMPOTENCY_KEY_REUSED", "同一幂等键不能对应不同 EDL/素材/参数", status=409
                    )
                if keyed and keyed.get("status") in {"queued", "running", "succeeded"}:
                    if keyed.get("status") != "succeeded" or await reusable(keyed):
                        return keyed, False
                if keyed:
                    # 同键失败后允许再次提交；旧任务保留用于审计。
                    jobs = [j for j in jobs if j is not keyed]
            # 成功结果只有在产物字节仍可复核时才复用。失败/中断允许同内容
            # 显式重试；queued/running 复用同一任务，避免双击产生重复 ffmpeg。
            existing = None
            for candidate in reversed(jobs):
                if candidate.get("renderHash") != plan["renderHash"]:
                    continue
                if candidate.get("status") not in {"queued", "running", "succeeded"}:
                    continue
                if candidate.get("status") == "succeeded" and not await reusable(candidate):
                    continue
                existing = candidate
                break
            if existing:
                if artifact_invalidated:
                    self._bump_save(project)
                return existing, False
            base_revision = body.get("baseRevision")
            if base_revision is not None:
                if (
                    isinstance(base_revision, bool)
                    or not isinstance(base_revision, int)
                    or base_revision < 0
                ):
                    raise RenderError(
                        "BASE_REVISION_INVALID", "baseRevision 必须是非负整数", status=400
                    )
                current = int(project.get("revision") or 0)
                if base_revision != current:
                    raise RenderError(
                        "REVISION_CONFLICT",
                        "项目 revision 已变化；请重新读取并确认 EDL",
                        status=409,
                        current_revision=current,
                    )

            render_id, asset_id = _new_id("rd"), _new_id("as")
            now = _now_iso()
            job = {
                "id": render_id,
                "kind": "sequence_render",
                "status": "queued",
                "progress": 0,
                "attempts": 1,
                "attemptHistory": [],
                "idempotencyKey": key or None,
                "edlHash": plan["edlHash"],
                "renderHash": plan["renderHash"],
                "sequenceSnapshot": plan["sequence"],
                "outputProfile": plan["profile"],
                "expectedDurationSec": plan["expectedDurationSec"],
                "durationToleranceSec": plan["durationToleranceSec"],
                "durationToleranceReason": plan["durationToleranceReason"],
                "shotIds": plan["shotIds"],
                "sourceAssetIds": plan["sourceAssetIds"],
                "clipIds": plan["clipIds"],
                "assetId": asset_id,
                "createdAt": now,
                "updatedAt": now,
                "errorCode": None,
                "errorMessage": None,
                "ffmpeg": None,
            }
            project.setdefault("renderJobs", []).append(job)
            self._bump_save(project)
        self._launch(project_id, render_id, 1)
        return job, True

    async def retry(self, project_id: str, render_id: str) -> dict[str, Any]:
        self._validate_project_id(project_id)
        async with self.store.lock(project_id):
            try:
                project = self.store.load(project_id)
            except FileNotFoundError as exc:
                raise RenderError("PROJECT_MISSING", "项目不存在", status=404) from exc
            job = find_render_job(project, render_id)
            if job is None:
                raise RenderError("RENDER_JOB_MISSING", "渲染任务不存在", status=404)
            if job.get("status") in {"queued", "running", "succeeded"}:
                return job
            job["attempts"] = int(job.get("attempts") or 1) + 1
            job["status"], job["progress"] = "queued", 0
            job["errorCode"], job["errorMessage"] = None, None
            job["updatedAt"] = _now_iso()
            self._bump_save(project)
            attempt = int(job["attempts"])
        self._launch(project_id, render_id, attempt)
        return job

    def _launch(self, project_id: str, render_id: str, attempt: int) -> None:
        task = asyncio.create_task(self._run(project_id, render_id, attempt))
        self._tasks.add(task)
        task.add_done_callback(self._tasks.discard)

    async def _run(self, project_id: str, render_id: str, attempt: int) -> None:
        async with self._slots:
            await self._run_locked(project_id, render_id, attempt)

    async def _run_locked(self, project_id: str, render_id: str, attempt: int) -> None:
        work_dir: Path | None = None
        target: Path | None = None
        job_asset_id = ""
        try:
            async with self.store.lock(project_id):
                project = self.store.load(project_id)
                job = find_render_job(project, render_id)
                if job is None or int(job.get("attempts") or 0) != attempt:
                    return
                if job.get("status") != "queued":
                    return
                job["status"], job["progress"] = "running", 10
                job["startedAt"] = job.get("startedAt") or _now_iso()
                job["updatedAt"] = _now_iso()
                self._bump_save(project)
                profile = job.get("outputProfile") or {}
                try:
                    plan = await asyncio.to_thread(
                        build_plan,
                        project,
                        job.get("sequenceSnapshot"),
                        {"width": profile.get("width"), "height": profile.get("height")},
                        asset_path=lambda a: self.store.asset_path(project_id, a),
                    )
                except RenderError as exc:
                    if exc.code == "EDL_MEDIA_MISSING":
                        raise RenderError(
                            "RENDER_MEDIA_MISSING",
                            "排队后源媒体丢失或不可读，未启动 ffmpeg；请重新导入后提交",
                            status=404,
                            errors=exc.errors,
                        ) from exc
                    raise
                if plan["renderHash"] != job.get("renderHash"):
                    raise RenderError(
                        "RENDER_INPUT_CHANGED",
                        "源素材或参数已变化；请按当前 EDL 重新提交",
                        status=409,
                    )
                job_asset_id = str(job.get("assetId") or "")
                target = self.store.assets_dir(project_id) / f"{job_asset_id}.mp4"
            work_dir = Path(
                tempfile.mkdtemp(prefix=".render-", dir=self.store.projects / project_id)
            )
            result = await asyncio.to_thread(execute_render, plan, work_dir, target)
            async with self.store.lock(project_id):
                project = self.store.load(project_id)
                job = find_render_job(project, render_id)
                if job is None or int(job.get("attempts") or 0) != attempt:
                    return
                asset = {
                    "id": job["assetId"],
                    "kind": "video",
                    "status": "ready",
                    "name": f"render-{str(job['assetId']).removeprefix('as_')}.mp4",
                    "relPath": f"{project_id}/assets/{job['assetId']}.mp4",
                    "bytes": result["bytes"],
                    "sha256": result["sha256"],
                    "width": result["probe"].get("width"),
                    "height": result["probe"].get("height"),
                    "durationSec": result["durationSec"],
                    "probe": result["probe"],
                    "createdAt": _now_iso(),
                    "origin": "render",
                    "tags": ["render", "sequence"],
                    "text": "canonical EDL sequence render",
                    "lineage": {
                        "action": "sequence_render",
                        "renderJobId": render_id,
                        "edlHash": job["edlHash"],
                        "renderHash": job["renderHash"],
                        "shotIds": job["shotIds"],
                        "sourceAssetIds": job["sourceAssetIds"],
                        "clipIds": job["clipIds"],
                        "order": list(range(1, len(job["clipIds"]) + 1)),
                        "outputProfile": result["ffmpeg"]["profile"],
                    },
                }
                project.setdefault("assets", []).append(asset)
                job.update(
                    {
                        "status": "succeeded",
                        "progress": 100,
                        "assetId": asset["id"],
                        "artifactId": asset["id"],
                        "durationSec": result["durationSec"],
                        "bytes": result["bytes"],
                        "sha256": result["sha256"],
                        "ffmpeg": result["ffmpeg"],
                        "lastFfmpeg": {
                            "tool": "ffmpeg",
                            "returnCode": result["ffmpeg"]["returnCode"],
                            "timedOut": False,
                            "timeoutSec": result["ffmpeg"]["timeoutSec"],
                        },
                        "finishedAt": _now_iso(),
                        "updatedAt": _now_iso(),
                        "errorCode": None,
                        "errorMessage": None,
                    }
                )
                self._bump_save(project)
        except asyncio.CancelledError:
            await self._failure(
                project_id,
                render_id,
                attempt,
                "RENDER_INTERRUPTED",
                "渲染任务被中断",
            )
            raise
        except RenderError as exc:
            await self._failure(
                project_id, render_id, attempt, exc.code, exc.message, process=exc.process
            )
        except Exception as exc:  # noqa: BLE001 - 后台异常必须可见
            await self._failure(
                project_id, render_id, attempt, "RENDER_INTERNAL", f"{type(exc).__name__}: {exc}"
            )
        finally:
            if work_dir:
                shutil.rmtree(work_dir, ignore_errors=True)
            if target is not None and target.is_file():
                try:
                    saved = self.store.load(project_id)
                    registered = any(
                        isinstance(a, dict) and a.get("id") == job_asset_id
                        for a in saved.get("assets") or []
                    )
                    if not registered:
                        target.unlink(missing_ok=True)
                except Exception:  # noqa: BLE001 - 清理不能覆盖原始错误
                    logging.getLogger(__name__).warning(
                        "render output cleanup failed: %s", target.name, exc_info=True
                    )

    async def _failure(
        self,
        project_id: str,
        render_id: str,
        attempt: int,
        code: str,
        message: str,
        *,
        process: dict[str, Any] | None = None,
    ) -> None:
        try:
            async with self.store.lock(project_id):
                project = self.store.load(project_id)
                job = find_render_job(project, render_id)
                if job is None or int(job.get("attempts") or 0) != attempt:
                    return
                job.setdefault("attemptHistory", []).append(
                    {
                        "attempt": attempt,
                        "status": "failed",
                        "errorCode": code,
                        "errorMessage": message,
                        **({"ffmpeg": process} if process else {}),
                        "finishedAt": _now_iso(),
                    }
                )
                job["status"] = "interrupted" if code == "RENDER_INTERRUPTED" else "failed"
                job["progress"] = 0
                job["errorCode"], job["errorMessage"] = code, message
                if process:
                    job["lastFfmpeg"] = process
                job["finishedAt"], job["updatedAt"] = _now_iso(), _now_iso()
                self._bump_save(project)
        except Exception:  # noqa: BLE001 - 项目损坏时只能留日志
            logging.getLogger(__name__).exception(
                "render failure persistence failed: %s", render_id
            )


def recover_interrupted_renders(store: Store) -> int:
    """重启后不把遗留 queued/running 渲染继续假装运行。"""
    count = 0
    for path in store.projects.glob("st_*.json"):
        try:
            project = store.load(path.stem, normalize_edl=False)
            changed = False
            for job in project.get("renderJobs") or []:
                if isinstance(job, dict) and job.get("status") in {"queued", "running"}:
                    job["status"] = "interrupted"
                    job["errorCode"] = "RENDER_INTERRUPTED"
                    job["errorMessage"] = "网关重启导致渲染中断；可显式重试"
                    job["updatedAt"] = _now_iso()
                    changed, count = True, count + 1
            if changed:
                project["revision"] = int(project.get("revision") or 0) + 1
                store.save(project)
        except Exception:  # noqa: BLE001 - 坏项目不应阻止其他项目路由注册
            continue
    return count


__all__ = [
    "MAX_CLIPS",
    "MAX_TOTAL_SEC",
    "MAX_OUTPUT_WIDTH",
    "MAX_OUTPUT_HEIGHT",
    "RENDER_TIMEOUT_SEC",
    "RenderError",
    "SequenceRenderService",
    "build_plan",
    "duration_tolerance",
    "edl_hash",
    "execute_render",
    "find_render_job",
    "probe_media",
    "recover_interrupted_renders",
]
