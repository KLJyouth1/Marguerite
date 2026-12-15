"""Task 11：canonical EDL → 真实 ffmpeg 渲染与资产回写。

画面断言不是 ``Path.exists``：输出首/中/尾帧经 ffmpeg 解码为 RGB，与对应
源帧逐像素比较；音频以 PCM RMS 验证 mute/volume。失败路径使用可控子进程，
另保留真实 ffmpeg 集成测试（本机缺失时明确 skip，不计为通过）。
"""

# WALLCLOCK-OK: 时长/容差断言来自固定渲染夹具与 ffprobe 实测，不是墙钟竞速。

from __future__ import annotations

import asyncio
import hashlib
import json
import os
import shutil
import subprocess
from pathlib import Path
from typing import Any

import httpx
import pytest

from opensquilla.gateway import studio_render
from opensquilla.gateway.studio import StudioStore, register_studio_routes

FFMPEG = shutil.which("ffmpeg")
FFPROBE = shutil.which("ffprobe")
requires_ffmpeg = pytest.mark.skipif(
    FFMPEG is None or FFPROBE is None, reason="ffmpeg/ffprobe unavailable"
)
PID = "st_a11e0001"


def _run(command: list[str], *, timeout: int = 60) -> subprocess.CompletedProcess[str]:
    proc = subprocess.run(
        command, capture_output=True, text=True, encoding="utf-8", errors="replace", timeout=timeout
    )
    assert proc.returncode == 0, proc.stderr[-2000:]
    return proc


def _striped_av(path: Path, colors: list[str], segment: float, frequency: int) -> float:
    """每段固定颜色 + 连续正弦音；总时长 = colors*segment。"""
    total = len(colors) * segment
    command = [FFMPEG or "ffmpeg", "-y", "-v", "error"]
    for color in colors:
        command.extend(["-f", "lavfi", "-i", f"color=c={color}:s=160x90:r=24:d={segment}"])
    command.extend(
        [
            "-f",
            "lavfi",
            "-i",
            f"sine=frequency={frequency}:sample_rate=48000:duration={total}",
            "-filter_complex",
            "".join(f"[{i}:v]setsar=1,format=yuv420p[v{i}];" for i in range(len(colors)))
            + "".join(f"[v{i}]" for i in range(len(colors)))
            + f"concat=n={len(colors)}:v=1:a=0[vout]",
            "-map",
            "[vout]",
            "-map",
            f"{len(colors)}:a:0",
            "-c:v",
            "libx264",
            "-preset",
            "veryfast",
            "-crf",
            "18",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-b:a",
            "96k",
            "-ar",
            "48000",
            "-ac",
            "2",
            "-t",
            str(total),
            str(path),
        ]
    )
    _run(command)
    return total


def _clip(
    clip_id: str,
    asset_id: str,
    *,
    start: float,
    source_in: float,
    source_out: float,
    shot_id: str = "sh_a",
    muted: bool = False,
    volume: float = 1.0,
    track: str = "video",
) -> dict[str, Any]:
    return {
        "id": clip_id,
        "assetId": asset_id,
        "shotId": shot_id,
        "track": track,
        "sourceIn": source_in,
        "sourceOut": source_out,
        "timelineStart": start,
        "duration": source_out - source_in,
        "enabled": True,
        "volume": volume,
        "muted": muted,
    }


def _project(
    assets: list[dict[str, Any]], clips: list[dict[str, Any]], *, audio_clips=None
) -> dict[str, Any]:
    return {
        "id": PID,
        "schemaVersion": 2,
        "revision": 1,
        "title": "Task11 render",
        "brief": {"logline": "", "genre": "", "style": "", "aspectRatio": "16:9", "language": "en"},
        "scenes": [],
        "shots": [{"id": "sh_a"}, {"id": "sh_b"}],
        "assets": assets,
        "jobs": [],
        "sequence": {
            "id": "seq_main",
            "version": 1,
            "fps": 24,
            "timeUnit": "seconds",
            "tracks": [
                {"id": "video", "kind": "video", "index": 0, "clips": clips},
                {"id": "audio", "kind": "audio", "index": 1, "clips": audio_clips or []},
            ],
        },
        "canvas": {"nodes": [], "viewport": {"x": 0, "y": 0, "zoom": 1}},
    }


def _asset(
    asset_id: str, path: Path, duration: float, shot_id: str, kind: str = "video"
) -> dict[str, Any]:
    return {
        "id": asset_id,
        "kind": kind,
        "name": path.name,
        "relPath": f"{PID}/assets/{path.name}",
        "bytes": path.stat().st_size,
        "sha256": hashlib.sha256(path.read_bytes()).hexdigest(),
        "durationSec": duration,
        "createdAt": "2026-12-05T00:00:00+0000",
        "origin": "upload",
        "tags": [],
        "text": "",
        "lineage": {"shotId": shot_id},
    }


def _client(store: StudioStore) -> tuple[httpx.AsyncClient, Any]:
    from starlette.applications import Starlette

    app = Starlette()
    register_studio_routes(app, store=store)
    transport = httpx.ASGITransport(app=app)
    return httpx.AsyncClient(transport=transport, base_url="http://test"), app


async def _wait(
    client: httpx.AsyncClient, render_id: str, *, expected: str | None = None
) -> dict[str, Any]:
    deadline = asyncio.get_running_loop().time() + 45
    while True:
        response = await client.get(f"/api/studio/projects/{PID}/renders/{render_id}")
        assert response.status_code == 200, response.text
        job = response.json()["renderJob"]
        if job["status"] in {"succeeded", "failed", "interrupted"}:
            if expected is not None:
                assert job["status"] == expected, json.dumps(job, ensure_ascii=False)
            return response.json()
        if asyncio.get_running_loop().time() > deadline:
            raise AssertionError(f"render did not finish: {json.dumps(job, ensure_ascii=False)}")
        await asyncio.sleep(0.02)


def _raw_rgb(path: Path, at: float, *, size: str = "32x18") -> bytes:
    proc = subprocess.run(
        [
            FFMPEG or "ffmpeg",
            "-v",
            "error",
            "-ss",
            str(at),
            "-i",
            str(path),
            "-frames:v",
            "1",
            "-vf",
            f"scale={size}",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgb24",
            "-",
        ],
        capture_output=True,
        timeout=30,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr.decode("utf-8", "replace")
    assert len(proc.stdout) == 32 * 18 * 3
    return proc.stdout


def _frame_mae(left: bytes, right: bytes) -> float:
    return sum(abs(a - b) for a, b in zip(left, right)) / len(left)


def _assert_source_frame(
    output: Path, output_at: float, source: Path, source_at: float, label: str
) -> float:
    actual = _raw_rgb(output, output_at)
    expected = _raw_rgb(source, source_at)
    mae = _frame_mae(actual, expected)
    assert mae < 18.0, f"{label}: output/source MAE={mae:.2f}"
    return mae


def _pcm_rms(path: Path, start: float, duration: float) -> float:
    proc = subprocess.run(
        [
            FFMPEG or "ffmpeg",
            "-v",
            "error",
            "-ss",
            str(start),
            "-t",
            str(duration),
            "-i",
            str(path),
            "-vn",
            "-ac",
            "1",
            "-ar",
            "8000",
            "-f",
            "s16le",
            "-",
        ],
        capture_output=True,
        timeout=30,
        check=False,
    )
    assert proc.returncode == 0, proc.stderr.decode("utf-8", "replace")
    samples = proc.stdout
    if not samples:
        return 0.0
    total = 0
    for index in range(0, len(samples) - 1, 2):
        value = int.from_bytes(samples[index : index + 2], "little", signed=True)
        total += value * value
    return (total / max(1, len(samples) // 2)) ** 0.5


@requires_ffmpeg
async def test_real_render_trims_reorders_mixes_and_registers_ready_asset(tmp_path: Path) -> None:
    store = StudioStore(tmp_path)
    assets_dir = store.assets_dir(PID)
    assets_dir.mkdir(parents=True)
    source_a = assets_dir / "as_a.mp4"
    source_b = assets_dir / "as_b.mp4"
    duration_a = _striped_av(source_a, ["red", "green", "blue", "white"], 0.8, 440)
    duration_b = _striped_av(source_b, ["yellow", "magenta"], 0.8, 880)
    assets = [
        _asset("as_a", source_a, duration_a, "sh_a"),
        _asset("as_b", source_b, duration_b, "sh_b"),
    ]
    # shots 顺序 A→B；EDL 故意 B→A。B 裁剪并静音，A 裁剪且音量 0.25。
    clips = [
        _clip("clip_b", "as_b", shot_id="sh_b", start=0, source_in=0.8, source_out=1.4, muted=True),
        _clip(
            "clip_a", "as_a", shot_id="sh_a", start=0.6, source_in=1.6, source_out=2.8, volume=0.25
        ),
    ]
    store.save(_project(assets, clips))
    async with httpx.AsyncClient(
        transport=httpx.ASGITransport(app=_client(store)[1]), base_url="http://test"
    ) as client:
        response = await client.post(
            f"/api/studio/projects/{PID}/render",
            json={"baseRevision": 1, "width": 160, "height": 90, "idempotencyKey": "task11-main"},
        )
        assert response.status_code == 202, response.text
        render_id = response.json()["renderJob"]["id"]
        payload = await _wait(client, render_id, expected="succeeded")
        asset_id = payload["asset"]["id"]
        assert payload["asset"]["status"] == "ready"
        assert payload["asset"]["bytes"] > 0
        assert len(payload["asset"]["sha256"]) == 64
        assert payload["playbackUrl"] == f"/api/studio/media/{PID}/{asset_id}"
        project_response = await client.get(f"/api/studio/projects/{PID}")
        assert project_response.status_code == 200
        project_asset = next(
            a for a in project_response.json()["project"]["assets"] if a["id"] == asset_id
        )
        assert project_asset["sha256"] == payload["asset"]["sha256"]
        assert project_asset["bytes"] == payload["asset"]["bytes"]
        assert project_asset["durationSec"] == payload["renderJob"]["durationSec"]
        assert project_asset["lineage"]["renderJobId"] == render_id
        assert project_asset["lineage"]["clipIds"] == ["clip_b", "clip_a"]
        assert payload["asset"]["lineage"]["edlHash"] == payload["edlHash"]
        assert payload["asset"]["lineage"]["shotIds"] == ["sh_b", "sh_a"]
        assert payload["asset"]["lineage"]["sourceAssetIds"] == ["as_b", "as_a"]
        assert payload["renderJob"]["ffmpeg"]["returnCode"] == 0

        media = await client.get(f"/api/studio/media/{PID}/{asset_id}")
        assert media.status_code == 200 and media.headers["content-type"].startswith("video/mp4")
        before_repeat = store.load(PID)
        repeated = await client.post(
            f"/api/studio/projects/{PID}/render",
            json={"baseRevision": 1, "width": 160, "height": 90, "idempotencyKey": "task11-main"},
        )
        assert repeated.status_code == 200, repeated.text
        assert repeated.json()["renderJob"]["id"] == render_id
        assert len(store.load(PID)["assets"]) == len(before_repeat["assets"]) == 3
        same_edl = await client.post(
            f"/api/studio/projects/{PID}/render",
            json={"width": 160, "height": 90},
        )
        assert same_edl.status_code == 200, same_edl.text
        assert same_edl.json()["renderJob"]["id"] == render_id
        assert len(store.load(PID)["assets"]) == 3

    assert studio_render._sha256_file(source_a) == assets[0]["sha256"]
    assert studio_render._sha256_file(source_b) == assets[1]["sha256"]
    output = store.projects / payload["asset"]["relPath"]
    probe = studio_render.probe_media(output)
    assert probe["hasVideo"] and probe["hasAudio"]
    assert (probe["width"], probe["height"], probe["sampleRate"], probe["channels"]) == (
        160,
        90,
        48000,
        2,
    )
    assert abs(probe["durationSec"] - 1.8) <= payload["renderJob"]["durationToleranceSec"]
    assert probe["pixelFormat"] == "yuv420p"
    assert probe["avgFrameRate"] == pytest.approx(24.0)

    # 首帧=B 源 0.9s（magenta）；中=A 源 1.9s（blue）；尾=A 源 2.65s（white）。
    frame_mae = {
        "first_B_trim": _assert_source_frame(output, 0.10, source_b, 0.90, "first/B-trim"),
        "middle_A_trim": _assert_source_frame(output, 0.90, source_a, 1.90, "middle/A-trim"),
        "tail_A_trim": _assert_source_frame(output, 1.65, source_a, 2.65, "tail/A-trim"),
    }

    muted_rms = _pcm_rms(output, 0.12, 0.30)
    active_rms = _pcm_rms(output, 0.85, 0.30)
    source_rms = _pcm_rms(source_a, 1.85, 0.30)
    assert muted_rms < 20, f"muted B RMS={muted_rms}"
    assert source_rms > 100
    assert active_rms / source_rms == pytest.approx(0.25, abs=0.10), (active_rms, source_rms)

    evidence = {
        "sourceMedia": [
            {"assetId": "as_a", "path": source_a.name, "durationSec": duration_a},
            {"assetId": "as_b", "path": source_b.name, "durationSec": duration_b},
        ],
        "edlHash": payload["edlHash"],
        "renderHash": payload["renderJob"]["renderHash"],
        "renderJobId": render_id,
        "assetId": asset_id,
        "sha256": payload["asset"]["sha256"],
        "bytes": payload["asset"]["bytes"],
        "expectedDurationSec": payload["renderJob"]["expectedDurationSec"],
        "durationToleranceSec": payload["renderJob"]["durationToleranceSec"],
        "durationToleranceReason": payload["renderJob"]["durationToleranceReason"],
        "ffmpeg": payload["renderJob"]["ffmpeg"],
        "ffprobe": probe,
        "frameMae": frame_mae,
        "audioRms": {
            "muted_B": muted_rms,
            "active_A": active_rms,
            "source_A": source_rms,
            "activeSourceRatio": active_rms / source_rms,
            "volumeSetting": 0.25,
        },
        "playbackUrl": payload["playbackUrl"],
        "note": (
            "帧 MAE<18/255；RMS 来自 PCM s16le 解码，比例容差 ±0.10；"
            "证据文件仅含测试夹具文件名。"
        ),
    }
    evidence_dir_value = os.environ.get("TASK11_EVIDENCE_DIR")
    if evidence_dir_value:
        evidence_dir = Path(evidence_dir_value)
        evidence_dir.mkdir(parents=True, exist_ok=True)
        shutil.copy2(source_a, evidence_dir / "source-a.mp4")
        shutil.copy2(source_b, evidence_dir / "source-b.mp4")
        shutil.copy2(output, evidence_dir / "sequence-output.mp4")
        for label, at in (("first", 0.10), ("middle", 0.90), ("tail", 1.65)):
            _run(
                [
                    FFMPEG or "ffmpeg",
                    "-y",
                    "-v",
                    "error",
                    "-ss",
                    str(at),
                    "-i",
                    str(output),
                    "-frames:v",
                    "1",
                    str(evidence_dir / f"output-{label}.png"),
                ]
            )
        probe_proc = _run(
            [
                FFPROBE or "ffprobe",
                "-v",
                "error",
                "-show_streams",
                "-show_format",
                "-of",
                "json",
                str(output),
            ]
        )
        (evidence_dir / "ffprobe-output.json").write_text(probe_proc.stdout, encoding="utf-8")
        evidence["artifacts"] = {
            "sources": ["source-a.mp4", "source-b.mp4"],
            "output": "sequence-output.mp4",
            "frames": ["output-first.png", "output-middle.png", "output-tail.png"],
            "ffprobe": "ffprobe-output.json",
        }
        (evidence_dir / "evidence.json").write_text(
            json.dumps(evidence, ensure_ascii=False, indent=2), encoding="utf-8"
        )

    saved = store.load(PID)
    assert saved["revision"] >= 4
    assert next(j for j in saved["renderJobs"] if j["id"] == render_id)["status"] == "succeeded"
    assert not list((store.projects / PID).glob(".render-*"))


@requires_ffmpeg
async def test_corrupt_media_fails_without_ready_asset(tmp_path: Path) -> None:
    store, client, pid = await _submit_single_source(tmp_path, "corrupt")
    payload = await _wait(client, _last_job_id(store), expected="failed")
    assert payload["renderJob"]["errorCode"] == "RENDER_MEDIA_INVALID"
    assert payload["asset"] is None
    source = store.assets_dir(pid) / "as_a.mp4"
    assert str(source) not in (payload["renderJob"]["errorMessage"] or "")
    assert source.as_posix() not in (payload["renderJob"]["errorMessage"] or "")
    saved = store.load(pid)
    assert len(saved["assets"]) == 1
    assert not any(a.get("origin") == "render" for a in saved["assets"])


async def test_missing_media_rejected_before_job_and_ffmpeg(tmp_path: Path, monkeypatch) -> None:
    called = False

    def fail_if_called(*args, **kwargs):
        nonlocal called
        called = True
        raise AssertionError("ffmpeg must not run for missing media")

    monkeypatch.setattr(studio_render, "execute_render", fail_if_called)
    store = StudioStore(tmp_path)
    assets_dir = store.assets_dir(PID)
    assets_dir.mkdir(parents=True)
    path = assets_dir / "as_a.mp4"
    path.write_bytes(b"missing")
    asset = _asset("as_a", path, 1.0, "sh_a")
    path.unlink()
    store.save(_project([asset], [_clip("c1", "as_a", start=0, source_in=0, source_out=0.5)]))
    _, app = _client(store)
    async with httpx.AsyncClient(
        transport=httpx.ASGITransport(app=app), base_url="http://test"
    ) as client:
        response = await client.post(f"/api/studio/projects/{PID}/render", json={})
    assert response.status_code == 404
    assert response.json()["code"] == "EDL_MEDIA_MISSING"
    assert called is False
    assert store.load(PID).get("renderJobs", []) == []


async def test_ffmpeg_absent_visible_failure_without_ready_asset(
    tmp_path: Path, monkeypatch
) -> None:
    store = StudioStore(tmp_path)
    path = store.assets_dir(PID) / "as_a.mp4"
    path.parent.mkdir(parents=True)
    path.write_bytes(b"not probed because ffmpeg lookup happens first")
    asset = _asset("as_a", path, 0.5, "sh_a")
    store.save(_project([asset], [_clip("c1", "as_a", start=0, source_in=0, source_out=0.4)]))
    real_which = shutil.which

    def no_ffmpeg(name: str):
        return None if name == "ffmpeg" else real_which(name)

    monkeypatch.setattr(studio_render.shutil, "which", no_ffmpeg)
    _, app = _client(store)
    async with httpx.AsyncClient(
        transport=httpx.ASGITransport(app=app), base_url="http://test"
    ) as client:
        response = await client.post(
            f"/api/studio/projects/{PID}/render", json={"width": 160, "height": 90}
        )
        assert response.status_code == 202, response.text
        rid = response.json()["renderJob"]["id"]
        payload = await _wait(client, rid, expected="failed")
    assert payload["renderJob"]["errorCode"] == "RENDER_FFMPEG_UNAVAILABLE"
    assert payload["asset"] is None
    assert len(store.load(PID)["assets"]) == 1


async def test_ffprobe_absent_fails_before_ffmpeg_without_ready_asset(
    tmp_path: Path, monkeypatch
) -> None:
    store = StudioStore(tmp_path)
    path = store.assets_dir(PID) / "as_a.mp4"
    path.parent.mkdir(parents=True)
    path.write_bytes(b"probe lookup happens before content decode")
    asset = _asset("as_a", path, 0.5, "sh_a")
    store.save(_project([asset], [_clip("c1", "as_a", start=0, source_in=0, source_out=0.4)]))
    real_which = shutil.which

    def no_ffprobe(name: str):
        return None if name == "ffprobe" else real_which(name)

    monkeypatch.setattr(studio_render.shutil, "which", no_ffprobe)
    _, app = _client(store)
    async with httpx.AsyncClient(
        transport=httpx.ASGITransport(app=app), base_url="http://test"
    ) as client:
        response = await client.post(
            f"/api/studio/projects/{PID}/render", json={"width": 160, "height": 90}
        )
        rid = response.json()["renderJob"]["id"]
        payload = await _wait(client, rid, expected="failed")
    assert payload["renderJob"]["errorCode"] == "RENDER_FFPROBE_UNAVAILABLE"
    assert payload["asset"] is None
    assert len(store.load(PID)["assets"]) == 1


@requires_ffmpeg
async def test_failed_render_retry_succeeds_with_attempt_history(
    tmp_path: Path, monkeypatch
) -> None:
    store = StudioStore(tmp_path)
    source = store.assets_dir(PID) / "as_a.mp4"
    source.parent.mkdir(parents=True)
    _make_minimal_video(source)
    asset = _asset("as_a", source, 0.5, "sh_a")
    store.save(_project([asset], [_clip("c1", "as_a", start=0, source_in=0, source_out=0.4)]))

    def fail_once(command, *, timeout):
        return subprocess.CompletedProcess(command, 1, stdout="", stderr="injected encode failure")

    real_run = studio_render.run_ffmpeg
    monkeypatch.setattr(studio_render, "run_ffmpeg", fail_once)
    _, app = _client(store)
    async with httpx.AsyncClient(
        transport=httpx.ASGITransport(app=app), base_url="http://test"
    ) as client:
        response = await client.post(
            f"/api/studio/projects/{PID}/render", json={"width": 160, "height": 90}
        )
        rid = response.json()["renderJob"]["id"]
        await _wait(client, rid, expected="failed")
        monkeypatch.setattr(studio_render, "run_ffmpeg", real_run)
        retry = await client.post(f"/api/studio/projects/{PID}/renders/{rid}/retry")
        assert retry.status_code == 202, retry.text
        payload = await _wait(client, rid, expected="succeeded")
    job = payload["renderJob"]
    assert job["attempts"] == 2
    assert [row["attempt"] for row in job["attemptHistory"]] == [1]
    assert job["attemptHistory"][0]["errorCode"] == "RENDER_FFMPEG_FAILED"
    assert job["ffmpeg"]["returnCode"] == 0
    assert job["lastFfmpeg"]["returnCode"] == 0
    assert job["lastFfmpeg"]["timedOut"] is False
    assert payload["asset"]["status"] == "ready"
    assert len([a for a in store.load(PID)["assets"] if a.get("origin") == "render"]) == 1


@pytest.mark.parametrize("mode", ["exit", "timeout"])
async def test_nonzero_exit_and_timeout_do_not_register_asset(
    tmp_path: Path, monkeypatch, mode: str
) -> None:
    store = StudioStore(tmp_path)
    source = store.assets_dir(PID) / "as_a.mp4"
    source.parent.mkdir(parents=True)
    _make_minimal_video(source)
    asset = _asset("as_a", source, 0.5, "sh_a")
    store.save(_project([asset], [_clip("c1", "as_a", start=0, source_in=0, source_out=0.4)]))

    def fake_run(command, *, timeout):
        if mode == "timeout":
            raise subprocess.TimeoutExpired(command, timeout)
        return subprocess.CompletedProcess(command, 1, stdout="", stderr=f"bad input {source}")

    monkeypatch.setattr(studio_render, "run_ffmpeg", fake_run)
    _, app = _client(store)
    async with httpx.AsyncClient(
        transport=httpx.ASGITransport(app=app), base_url="http://test"
    ) as client:
        response = await client.post(
            f"/api/studio/projects/{PID}/render", json={"width": 160, "height": 90}
        )
        assert response.status_code == 202, response.text
        rid = response.json()["renderJob"]["id"]
        payload = await _wait(client, rid, expected="failed")
    code = "RENDER_TIMEOUT" if mode == "timeout" else "RENDER_FFMPEG_FAILED"
    assert payload["renderJob"]["errorCode"] == code
    assert str(source) not in payload["renderJob"]["errorMessage"]
    process = payload["renderJob"]["lastFfmpeg"]
    assert process["tool"] == "ffmpeg"
    assert process["timedOut"] is (mode == "timeout")
    assert process["returnCode"] is (None if mode == "timeout" else 1)
    assert process["timeoutSec"] == studio_render.RENDER_TIMEOUT_SEC
    saved = store.load(PID)
    assert len(saved["assets"]) == 1
    assert not (store.assets_dir(PID) / f"{payload['renderJob']['assetId']}.mp4").exists()
    assert not list((store.projects / PID).glob(".render-*"))


async def test_idempotency_key_type_and_length_are_bounded(tmp_path: Path) -> None:
    store = StudioStore(tmp_path)
    path = store.assets_dir(PID) / "as_a.mp4"
    path.parent.mkdir(parents=True)
    path.write_bytes(b"x")
    asset = _asset("as_a", path, 1.0, "sh_a")
    store.save(_project([asset], [_clip("c1", "as_a", start=0, source_in=0, source_out=0.5)]))
    _, app = _client(store)
    async with httpx.AsyncClient(
        transport=httpx.ASGITransport(app=app), base_url="http://test"
    ) as client:
        for value in (123, ["k"], "x" * 129):
            response = await client.post(
                f"/api/studio/projects/{PID}/render", json={"idempotencyKey": value}
            )
            assert response.status_code == 400, response.text
            assert response.json()["code"] == "RENDER_IDEMPOTENCY_KEY_INVALID"
        invalid_project = await client.post("/api/studio/projects/not-a-project/render", json={})
        assert invalid_project.status_code == 400
        assert invalid_project.json()["code"] == "PROJECT_ID_INVALID"
        invalid_detail = await client.get(
            "/api/studio/projects/not-a-project/renders/rd_missing"
        )
        assert invalid_detail.status_code == 400
        assert invalid_detail.json()["code"] == "PROJECT_ID_INVALID"
        invalid_retry = await client.post(
            "/api/studio/projects/not-a-project/renders/rd_missing/retry"
        )
        assert invalid_retry.status_code == 400
        assert invalid_retry.json()["code"] == "PROJECT_ID_INVALID"
    assert store.load(PID).get("renderJobs", []) == []


async def test_output_limit_and_edl_hash_ignore_ui_fields(tmp_path: Path) -> None:
    sequence = {
        "id": "s",
        "version": 1,
        "fps": 24,
        "tracks": [
            {"id": "v", "kind": "video", "index": 0, "clips": [{"id": "c", "muted": False}]}
        ],
    }
    assert studio_render.edl_hash(sequence) == studio_render.edl_hash(
        {
            **sequence,
            "uiOnly": {"zoom": 2},
            "tracks": [{**sequence["tracks"][0], "ui": 1}],
        }
    )
    changed = json.loads(json.dumps(sequence))
    changed["tracks"][0]["clips"][0]["muted"] = True
    assert studio_render.edl_hash(sequence) != studio_render.edl_hash(changed)

    store = StudioStore(tmp_path)
    path = store.assets_dir(PID) / "as_a.mp4"
    path.parent.mkdir(parents=True)
    path.write_bytes(b"x")
    asset = _asset("as_a", path, 1.0, "sh_a")
    store.save(_project([asset], [_clip("c1", "as_a", start=0, source_in=0, source_out=0.5)]))
    _, app = _client(store)
    async with httpx.AsyncClient(
        transport=httpx.ASGITransport(app=app), base_url="http://test"
    ) as client:
        response = await client.post(
            f"/api/studio/projects/{PID}/render", json={"width": 3840, "height": 2160}
        )
    assert response.status_code == 400
    assert response.json()["code"] == "RENDER_PROFILE_LIMIT"


@requires_ffmpeg
async def test_disabled_video_and_external_audio_track_are_honored(tmp_path: Path) -> None:
    store = StudioStore(tmp_path)
    assets_dir = store.assets_dir(PID)
    assets_dir.mkdir(parents=True)
    video = assets_dir / "as_v.mp4"
    audio = assets_dir / "as_audio.wav"
    _striped_av(video, ["red"], 1.0, 440)
    _run(
        [
            FFMPEG or "ffmpeg",
            "-y",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=880:sample_rate=48000:duration=1.0",
            "-c:a",
            "pcm_s16le",
            str(audio),
        ]
    )
    video_asset = _asset("as_v", video, 1.0, "sh_a")
    audio_asset = _asset("as_audio", audio, 1.0, "", kind="audio")
    disabled = _clip("clip_off", "as_v", start=0, source_in=0, source_out=0.5)
    disabled["enabled"] = False
    enabled = _clip("clip_on", "as_v", start=0, source_in=0, source_out=0.6)
    external = _clip(
        "clip_music",
        "as_audio",
        start=0,
        source_in=0,
        source_out=0.6,
        track="audio",
        volume=0.5,
    )
    external["shotId"] = None
    store.save(_project([video_asset, audio_asset], [disabled, enabled], audio_clips=[external]))
    _, app = _client(store)
    async with httpx.AsyncClient(
        transport=httpx.ASGITransport(app=app), base_url="http://test"
    ) as client:
        response = await client.post(
            f"/api/studio/projects/{PID}/render", json={"width": 160, "height": 90}
        )
        rid = response.json()["renderJob"]["id"]
        payload = await _wait(client, rid, expected="succeeded")
    assert payload["renderJob"]["clipIds"] == ["clip_on", "clip_music"]
    output = store.projects / payload["asset"]["relPath"]
    assert abs(studio_render.probe_media(output)["durationSec"] - 0.6) < 0.15
    # 禁用片段不能把总时长拖到 1.1s；外部音乐与视频原声混合后仍有实际 PCM 能量。
    assert _pcm_rms(output, 0.1, 0.3) > 100


async def test_clip_count_duration_and_revision_limits(tmp_path: Path) -> None:
    store = StudioStore(tmp_path)
    path = store.assets_dir(PID) / "as_a.mp4"
    path.parent.mkdir(parents=True)
    path.write_bytes(b"x")
    asset = _asset("as_a", path, 400.0, "sh_a")
    project = _project([asset], [_clip("c1", "as_a", start=0, source_in=0, source_out=1)])
    store.save(project)
    _, app = _client(store)
    async with httpx.AsyncClient(
        transport=httpx.ASGITransport(app=app), base_url="http://test"
    ) as client:
        stale = await client.post(
            f"/api/studio/projects/{PID}/render",
            json={"baseRevision": 99, "width": 160, "height": 90},
        )
        assert stale.status_code == 409
        assert stale.json()["currentRevision"] == 1

        many = []
        for index in range(studio_render.MAX_CLIPS + 1):
            clip = _clip(f"c{index}", "as_a", start=index, source_in=0, source_out=1)
            many.append(clip)
        project["sequence"]["tracks"][0]["clips"] = many
        store.save(project)
        response = await client.post(f"/api/studio/projects/{PID}/render", json={})
        assert response.status_code == 400
        assert response.json()["code"] == "RENDER_CLIP_LIMIT"

        project["sequence"]["tracks"][0]["clips"] = [
            _clip("long", "as_a", start=0, source_in=0, source_out=studio_render.MAX_TOTAL_SEC + 1)
        ]
        store.save(project)
        response = await client.post(f"/api/studio/projects/{PID}/render", json={})
        assert response.status_code == 400
        assert response.json()["code"] == "RENDER_DURATION_LIMIT"


async def test_source_deleted_after_queue_marks_failed_and_cleans_tmp(
    tmp_path: Path, monkeypatch
) -> None:
    store = StudioStore(tmp_path)
    source = store.assets_dir(PID) / "as_a.mp4"
    source.parent.mkdir(parents=True)
    source.write_bytes(b"source disappears after plan")
    asset = _asset("as_a", source, 0.5, "sh_a")
    store.save(_project([asset], [_clip("c1", "as_a", start=0, source_in=0, source_out=0.4)]))
    _, app = _client(store)
    original_build_plan = studio_render.build_plan
    calls = 0

    def delete_on_worker_plan(*args, **kwargs):
        nonlocal calls
        calls += 1
        if calls == 2:
            source.unlink()
        return original_build_plan(*args, **kwargs)

    monkeypatch.setattr(studio_render, "build_plan", delete_on_worker_plan)
    async with httpx.AsyncClient(
        transport=httpx.ASGITransport(app=app), base_url="http://test"
    ) as client:
        response = await client.post(
            f"/api/studio/projects/{PID}/render", json={"width": 160, "height": 90}
        )
        assert response.status_code == 202, response.text
        rid = response.json()["renderJob"]["id"]
        payload = await _wait(client, rid, expected="failed")
    assert payload["renderJob"]["errorCode"] == "RENDER_MEDIA_MISSING"
    assert not list((store.projects / PID).glob(".render-*"))
    assert not (store.assets_dir(PID) / f"{rid}.mp4").exists()


@requires_ffmpeg
async def test_declared_duration_rounding_does_not_reject_valid_last_trim(
    tmp_path: Path,
) -> None:
    store = StudioStore(tmp_path)
    source = store.assets_dir(PID) / "as_a.mp4"
    source.parent.mkdir(parents=True)
    _make_minimal_video(source)
    # 实际 0.5s；旧项目/上游只记录两位小数时可能写成 0.4s。最终边界由
    # ffprobe 实测 + 帧/AAC 容差裁决，不能只信这份可能舍入的元数据。
    asset = _asset("as_a", source, 0.4, "sh_a")
    store.save(_project([asset], [_clip("c1", "as_a", start=0, source_in=0, source_out=0.5)]))
    _, app = _client(store)
    async with httpx.AsyncClient(
        transport=httpx.ASGITransport(app=app), base_url="http://test"
    ) as client:
        response = await client.post(
            f"/api/studio/projects/{PID}/render", json={"width": 160, "height": 90}
        )
        assert response.status_code == 202, response.text
        await _wait(client, response.json()["renderJob"]["id"], expected="succeeded")


async def test_successful_render_is_not_idempotently_reused_when_bytes_damaged(
    tmp_path: Path,
) -> None:
    store = StudioStore(tmp_path)
    source = store.assets_dir(PID) / "as_a.mp4"
    source.parent.mkdir(parents=True)
    _make_minimal_video(source)
    asset = _asset("as_a", source, 0.5, "sh_a")
    store.save(_project([asset], [_clip("c1", "as_a", start=0, source_in=0, source_out=0.4)]))
    _, app = _client(store)
    async with httpx.AsyncClient(
        transport=httpx.ASGITransport(app=app), base_url="http://test"
    ) as client:
        first = await client.post(
            f"/api/studio/projects/{PID}/render",
            json={"width": 160, "height": 90, "idempotencyKey": "damage-check"},
        )
        rid = first.json()["renderJob"]["id"]
        done = await _wait(client, rid, expected="succeeded")
        output = store.projects / done["asset"]["relPath"]

        output.write_bytes(b"externally truncated")
        repeated = await client.post(
            f"/api/studio/projects/{PID}/render",
            json={"width": 160, "height": 90, "idempotencyKey": "damage-check"},
        )
        assert repeated.status_code == 202, repeated.text
        second_id = repeated.json()["renderJob"]["id"]
        assert second_id != rid
        second = await _wait(client, second_id, expected="succeeded")
        assert second["asset"]["id"] != done["asset"]["id"]
        saved = store.load(PID)
        old_asset = next(a for a in saved["assets"] if a["id"] == done["asset"]["id"])
        assert old_asset["status"] == "unverified"
        assert old_asset.get("invalidReason") == "RENDER_ARTIFACT_MISSING" or old_asset.get(
            "invalidReason"
        ) == "RENDER_ARTIFACT_HASH_MISMATCH"
        assert (store.projects / second["asset"]["relPath"]).is_file()


def test_edl_hash_normalizes_numeric_spelling_but_not_meaning(tmp_path: Path) -> None:
    base = {
        "id": "s",
        "version": 1,
        "fps": 24,
        "tracks": [
            {
                "id": "video",
                "kind": "video",
                "index": 0,
                "clips": [
                    {
                        "id": "c",
                        "assetId": "as_a",
                        "sourceIn": 0,
                        "sourceOut": 1,
                        "timelineStart": 0,
                        "duration": 1,
                        "enabled": True,
                        "volume": 1,
                        "muted": False,
                    }
                ],
            }
        ],
    }
    equivalent = json.loads(json.dumps(base))
    equivalent["fps"] = 24.0
    clip = equivalent["tracks"][0]["clips"][0]
    for key in ("sourceIn", "sourceOut", "timelineStart", "duration", "volume"):
        clip[key] = float(clip[key])
    assert studio_render.edl_hash(base) == studio_render.edl_hash(equivalent)
    changed = json.loads(json.dumps(equivalent))
    changed["tracks"][0]["clips"][0]["volume"] = 0.5
    assert studio_render.edl_hash(base) != studio_render.edl_hash(changed)


async def test_cross_project_media_and_render_job_not_readable(tmp_path: Path) -> None:
    store = StudioStore(tmp_path)
    other_pid = "st_a11e0002"
    path = store.assets_dir(PID) / "as_a.mp4"
    path.parent.mkdir(parents=True)
    path.write_bytes(b"real-ish")
    asset = _asset("as_a", path, 1.0, "sh_a")
    store.save(_project([asset], [_clip("c1", "as_a", start=0, source_in=0, source_out=0.5)]))
    other = _project([], [])
    other["id"] = other_pid
    store.save(other)
    _, app = _client(store)
    async with httpx.AsyncClient(
        transport=httpx.ASGITransport(app=app), base_url="http://test"
    ) as client:
        assert (await client.get(f"/api/studio/media/{other_pid}/as_a")).status_code == 404
        assert (
            await client.get(f"/api/studio/projects/{other_pid}/renders/rd_missing")
        ).status_code == 404
        foreign = _clip("c_foreign", "as_a", start=0, source_in=0, source_out=0.5)
        response = await client.post(
            f"/api/studio/projects/{other_pid}/render",
            json={
                "sequence": {
                    "id": "seq_main",
                    "version": 1,
                    "fps": 24,
                    "timeUnit": "seconds",
                    "tracks": [
                        {"id": "video", "kind": "video", "index": 0, "clips": [foreign]},
                        {"id": "audio", "kind": "audio", "index": 1, "clips": []},
                    ],
                }
            },
        )
        assert response.status_code == 404
        assert response.json()["code"] == "EDL_ASSET_UNKNOWN"
        assert store.load(other_pid).get("renderJobs", []) == []


async def _submit_single_source(tmp_path: Path, kind: str):
    store = StudioStore(tmp_path)
    path = store.assets_dir(PID) / "as_a.mp4"
    path.parent.mkdir(parents=True)
    if kind == "corrupt":
        path.write_bytes(b"not a media file")
        duration = 1.0
    else:
        _make_minimal_video(path)
        duration = 0.5
    asset = _asset("as_a", path, duration, "sh_a")
    store.save(_project([asset], [_clip("c1", "as_a", start=0, source_in=0, source_out=0.4)]))
    _, app = _client(store)
    client = httpx.AsyncClient(transport=httpx.ASGITransport(app=app), base_url="http://test")
    response = await client.post(
        f"/api/studio/projects/{PID}/render", json={"width": 160, "height": 90}
    )
    assert response.status_code == 202, response.text
    return store, client, PID


def _last_job_id(store: StudioStore) -> str:
    return store.load(PID)["renderJobs"][-1]["id"]


def _make_minimal_video(path: Path) -> None:
    _run(
        [
            FFMPEG or "ffmpeg",
            "-y",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "color=c=blue:s=160x90:r=24:d=0.5",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=0.5",
            "-c:v",
            "libx264",
            "-pix_fmt",
            "yuv420p",
            "-c:a",
            "aac",
            "-shortest",
            str(path),
        ]
    )
