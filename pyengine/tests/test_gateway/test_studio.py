# WALLCLOCK-OK: duration/timecode 断言均为固定夹具的纯算术投影，非真实时钟测量
# （L337/397/398/435 为夹具字段算术；L507 是 ffprobe 读裁切产物的内容时长，
#   由固定输入 -t 1.0 决定，abs=0.06 只容帧边界舍入，与机器负载/编码耗时无关）
"""制片台后端用例：存储 / 校验 / 内容检索 / provider 解析 / 生成链路。

全部离线：生成链路用 `httpx.MockTransport` 冒充 muse2api，断言的是
「我们真正会发什么、拿到什么之后写回什么」。
"""

from __future__ import annotations

import json
from pathlib import Path

import httpx
import pytest
from starlette.applications import Starlette

from opensquilla.gateway import studio as studio_mod
from opensquilla.gateway.studio import (
    StudioGeneration,
    StudioStore,
    StudioValidationError,
    VIDEO_LIMITS,
    resolve_video_provider,
    search_assets,
    validate_project,
)


def _stage(**overrides):
    base = {
        "cameraHeightM": 1.5,
        "cameraDistanceM": 1.2,
        "focalLengthMm": 50,
        "apertureF": 2.0,
        "dof": "shallow",
        "cameraMove": "push_in",
        "durationSec": 10,
        "blocking": [{"actor": "lead", "position": "center", "facing": "away"}],
    }
    base.update(overrides)
    return base


def _project_with_shot(store: StudioStore):
    project = store.create("10s ferry")
    shot = {
        "id": "sh_1",
        "sceneId": "sc_1",
        "index": 1,
        "title": "背影推近",
        "durationSec": 5,
        "action": "她靠在栏杆上",
        "dialogue": "无口型、无对白",
        "audioNote": "后期：引擎低频 + 海浪 + 风声，无音乐",
        "stage": _stage(),
        "promptVersions": [
            {
                "id": "pv_1",
                "version": 1,
                "text": "Medium wide shot, slow push-in, teal-orange grade, no dialogue",
                "lang": "en",
                "params": _stage(),
                "compiledAt": "2026-11-15T18:00:00+0800",
            }
        ],
        "activePromptVersionId": "pv_1",
        "status": "prompted",
    }
    project["scenes"] = [{"id": "sc_1", "index": 1, "slug": "ferry-deck", "shotIds": ["sh_1"]}]
    project["shots"] = [shot]
    return store.save(project)


def test_validate_rejects_out_of_range_stage(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    project["shots"][0]["stage"]["focalLengthMm"] = 999
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "focalLengthMm" in str(exc.value)


def test_validate_rejects_dangling_first_frame(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    project["shots"][0]["firstFrameAssetId"] = "as_missing"
    with pytest.raises(StudioValidationError):
        validate_project(project)


def test_search_assets_matches_prompt_text_not_filename(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    project["assets"] = [
        {
            "id": "as_1",
            "kind": "video",
            "name": "a1b2c3.mp4",
            "tags": [],
            "text": "",
            "lineage": {"shotId": "sh_1", "promptVersionId": "pv_1"},
        }
    ]
    hits = search_assets(project, "teal orange")
    assert hits and hits[0]["asset"]["id"] == "as_1"
    assert "prompt" in hits[0]["matchedFields"]
    # 文件名没有命中任何词，仍然按内容命中 —— 这就是「不只按文件名」
    assert search_assets(project, "a1b2c3")[0]["matchedFields"] == ["name"]


def _write_models(tmp_path: Path, *, key_env: str = "MUSE2API_KEY") -> Path:
    payload = {
        "active": "muse-spark",
        "profiles": {
            "muse-spark": {
                "id": "muse-spark",
                "provider": "custom",
                "model": "muse-spark",
                "base_url": "http://127.0.0.1:1314/v1",
                "api_key_env": key_env,
                "capabilities": {
                    "video_output": True,
                    "video_endpoint": "/v1/videos/generations",
                },
            }
        },
    }
    path = tmp_path / "models.json"
    path.write_text(json.dumps(payload), encoding="utf-8")
    return path


def test_provider_reads_key_from_external_env_file(tmp_path, monkeypatch):
    models = _write_models(tmp_path)
    key_file = tmp_path / "muse.env"
    key_file.write_text("MUSE_API_KEY=local-secret\n", encoding="utf-8")
    monkeypatch.setenv("STUDIO_MODELS_JSON", str(models))
    monkeypatch.setenv("MARGUERITE_HOME", str(tmp_path / "home"))
    monkeypatch.setattr(studio_mod, "studio_root", lambda: tmp_path / "home" / "studio")
    options = tmp_path / "home" / "studio"
    options.mkdir(parents=True)
    (options / "provider.json").write_text(
        json.dumps({"apiKeyFile": str(key_file), "apiKeyVar": "MUSE_API_KEY", "model": "muse-video"}),
        encoding="utf-8",
    )
    provider = resolve_video_provider()
    assert not isinstance(provider, str)
    assert provider.model == "muse-video"
    assert provider.api_key == "local-secret"
    # 对外只暴露「哪个文件的哪个变量」，不含密钥值
    assert provider.key_source == "muse.env:MUSE_API_KEY"
    assert provider.url == "http://127.0.0.1:1314/v1/videos/generations"


def test_provider_reports_missing_key(tmp_path, monkeypatch):
    models = _write_models(tmp_path)
    monkeypatch.setenv("STUDIO_MODELS_JSON", str(models))
    monkeypatch.setenv("MARGUERITE_HOME", str(tmp_path / "home"))
    monkeypatch.setattr(studio_mod, "studio_root", lambda: tmp_path / "home" / "studio")
    monkeypatch.delenv("MUSE2API_KEY", raising=False)
    monkeypatch.delenv("MUSE_API_KEY", raising=False)
    provider = resolve_video_provider()
    assert not isinstance(provider, str)
    assert provider.missing_key is True
    assert provider.api_key_env == "MUSE2API_KEY"


@pytest.mark.asyncio
async def test_generation_success_writes_lineage_and_canvas(tmp_path, monkeypatch):
    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    pid = project["id"]
    job = {
        "id": "jb_1",
        "shotId": "sh_1",
        "promptVersionId": "pv_1",
        "prompt": "Medium wide shot, slow push-in",
        "status": "queued",
        "attempts": 1,
        "createdAt": studio_mod._now_iso(),
        "updatedAt": studio_mod._now_iso(),
        "log": [],
    }
    project["jobs"] = [job]
    project["shots"][0]["status"] = "generating"
    store.save(project)

    fake_key = "k"
    monkeypatch.setattr(
        studio_mod,
        "resolve_video_provider",
        lambda: studio_mod.VideoProvider(
            profile_id="muse-spark",
            base_url="http://127.0.0.1:1314/v1",
            endpoint="/v1/videos/generations",
            model="muse-video",
            api_key=fake_key,
            api_key_env="MUSE2API_KEY",
        ),
    )
    monkeypatch.setattr(StudioGeneration, "POLL_INTERVAL_S", 0)
    calls = {"submit": 0, "status": 0}

    def handler(request: httpx.Request) -> httpx.Response:
        url = str(request.url)
        if request.method == "POST" and url.endswith("/videos/generations"):
            calls["submit"] += 1
            body = json.loads(request.content)
            assert body["model"] == "muse-video"
            assert body["aspect_ratio"] == "16:9"
            assert body["size"] == VIDEO_LIMITS["nativeSize"]
            assert request.headers["authorization"] == f"Bearer {fake_key}"
            return httpx.Response(200, json={"id": "task_1", "status": "queued"})
        if request.method == "GET" and url.endswith("/videos/task_1"):
            calls["status"] += 1
            if calls["status"] < 2:
                return httpx.Response(200, json={"id": "task_1", "status": "processing", "progress": 40})
            return httpx.Response(
                200,
                json={"id": "task_1", "status": "completed", "url": "/v1/media/out.mp4"},
            )
        if request.method == "GET" and url.endswith("/v1/media/out.mp4"):
            return httpx.Response(200, content=b"\x00\x00\x00\x18ftypmp42fakevideo")
        return httpx.Response(404, text="unexpected")

    runner = StudioGeneration(store, transport=httpx.MockTransport(handler))
    await runner._run(pid, "jb_1")

    saved = store.load(pid)
    done = next(j for j in saved["jobs"] if j["id"] == "jb_1")
    assert done["status"] == "succeeded", done
    assert done["upstreamTaskId"] == "task_1"
    asset = saved["assets"][0]
    assert asset["lineage"]["shotId"] == "sh_1"
    assert asset["lineage"]["jobId"] == "jb_1"
    assert asset["lineage"]["promptVersionId"] == "pv_1"
    assert asset["lineage"]["model"] == "muse-video"
    assert asset["sha256"]
    assert saved["shots"][0]["status"] == "generated"
    kinds = {(n["kind"], n["status"]) for n in saved["workflow"]["nodes"] if n.get("shotId") == "sh_1"}
    assert ("generate", "done") in kinds and ("asset", "done") in kinds
    canvas_assets = [n for n in saved["canvas"]["nodes"] if n["kind"] == "asset"]
    assert canvas_assets and canvas_assets[0]["refId"] == asset["id"]
    # 产物字节真的落盘了
    assert (store.projects / asset["relPath"]).is_file()


@pytest.mark.asyncio
async def test_generation_provider_error_keeps_attempt_history(tmp_path, monkeypatch):
    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    pid = project["id"]
    project["jobs"] = [
        {
            "id": "jb_2",
            "shotId": "sh_1",
            "promptVersionId": "pv_1",
            "prompt": "x",
            "status": "queued",
            "attempts": 2,
            "createdAt": studio_mod._now_iso(),
            "updatedAt": studio_mod._now_iso(),
            "log": [],
        }
    ]
    store.save(project)
    monkeypatch.setattr(
        studio_mod,
        "resolve_video_provider",
        lambda: studio_mod.VideoProvider(
            profile_id="muse-spark",
            base_url="http://127.0.0.1:1314/v1",
            endpoint="/v1/videos/generations",
            model="muse-video",
            api_key="k",
            api_key_env="MUSE2API_KEY",
        ),
    )

    def handler(request: httpx.Request) -> httpx.Response:
        return httpx.Response(500, text="quota exhausted")

    runner = StudioGeneration(store, transport=httpx.MockTransport(handler))
    await runner._run(pid, "jb_2")

    saved = store.load(pid)
    job = next(j for j in saved["jobs"] if j["id"] == "jb_2")
    assert job["status"] == "failed"
    assert job["errorCode"] == "PROVIDER_HTTP_ERROR"
    assert "quota exhausted" in job["errorMessage"]
    assert job["attempts"] == 2
    assert saved["shots"][0]["status"] == "failed"


@pytest.mark.asyncio
async def test_generation_without_key_fails_fast(tmp_path, monkeypatch):
    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    pid = project["id"]
    project["jobs"] = [
        {
            "id": "jb_3",
            "shotId": "sh_1",
            "promptVersionId": "pv_1",
            "prompt": "x",
            "status": "queued",
            "attempts": 1,
            "createdAt": studio_mod._now_iso(),
            "updatedAt": studio_mod._now_iso(),
            "log": [],
        }
    ]
    store.save(project)
    monkeypatch.setattr(
        studio_mod,
        "resolve_video_provider",
        lambda: studio_mod.VideoProvider(
            profile_id="muse-spark",
            base_url="http://127.0.0.1:1314/v1",
            endpoint="/v1/videos/generations",
            model="muse-video",
            api_key="",
            api_key_env="MUSE2API_KEY",
            key_declared=True,
        ),
    )
    runner = StudioGeneration(store)
    await runner._run(pid, "jb_3")
    job = next(j for j in store.load(pid)["jobs"] if j["id"] == "jb_3")
    assert job["status"] == "failed"
    assert job["errorCode"] == "PROVIDER_MISSING_KEY"
    assert "MUSE2API_KEY" in job["errorMessage"]


def test_duration_check_flags_extra_seconds():
    check = studio_mod._duration_check({"stage": {"durationSec": 5.0}}, 10.0)
    assert check == {"specSec": 5.0, "actualSec": 10.0, "deltaSec": 5.0, "mismatch": True}
    # 时长缺失不猜，只给 None
    assert studio_mod._duration_check({"stage": {"durationSec": 5.0}}, None)["mismatch"] is False


def test_review_summary_keeps_unverified_separate_from_pass():
    report = {
        "kit_version": "review-kit/1.0",
        "verdict": {"code": "RETRY_OR_POST", "reason": "structure/performance below spec"},
        "probe": {
            "duration_s": 10.0,
            "video": {"width": 1280, "height": 720, "fps": 24, "frame_count": 240},
        },
        "checks": {
            "hard": [
                {"id": "P02", "metric": "aspect_ratio", "actual": 16 / 9, "expected": 16 / 9, "status": "PASS"},
                {"id": "P01", "metric": "resolution", "actual": "1280x720", "expected": "3840x2160", "status": "FAIL"},
            ],
            "segments": [
                {
                    "shot_id": "sh01",
                    "design_checks": [
                        {"metric": "face_detected_ratio", "actual": 0.0, "expected": 0.8, "status": "FAIL"}
                    ],
                },
                {
                    "shot_id": "sh02",
                    "design_checks": [
                        {"metric": "face_area_ratio_p50", "actual": None, "expected": 0.3, "status": "UNVERIFIED"}
                    ],
                },
            ],
            "prompt": [
                {
                    "id": "P10_three_shots",
                    "requirement": "one 10s clip with three shots",
                    "capability": "TEXT_ONLY_HIGH_RISK",
                    "actual": False,
                    "expected": True,
                    "status": "FAIL",
                }
            ],
        },
        "motion": {"sh01": {"class": "static", "jitter_rms_px": 0.357, "reliable": True}},
        "cuts": [],
    }
    summary = studio_mod._summarize_review(
        report,
        asset={"id": "as_1", "durationSec": 10.0},
        shot={"stage": {"durationSec": 5.0}},
        run_dir_name="as_1-rv_1",
        spec_path="spec.json",
        spec_sha256="deadbeef",
    )
    assert summary["counts"]["PASS"] == 1
    assert summary["counts"]["FAIL"] == 3
    assert summary["counts"]["UNVERIFIED"] == 1
    assert "P10_three_shots" in summary["failures"]
    assert "sh02:face_area_ratio_p50" in summary["unverified"]
    assert summary["camera"]["cutCount"] == 0
    assert "未检测到硬切" in summary["evidenceLine"]
    assert "face_detected_ratio=0" in summary["evidenceLine"]
    assert summary["duration"]["deltaSec"] == 5.0
    assert summary["duration"]["mismatch"] is True


def test_project_spec_for_single_shot_rewrites_windows_only(tmp_path):
    spec = {
        "spec_id": "spec_demo",
        "shots": [
            {"shot_id": "sh01", "timecode": {"in_s": 0.0, "out_s": 5.0, "duration_s": 5.0}},
            {"shot_id": "sh02", "timecode": {"in_s": 5.0, "out_s": 8.0, "duration_s": 3.0},
             "shot_plan": {"locks": {"S": {"duration_s": 3.0}}}},
            {"shot_id": "sh03", "timecode": {"in_s": 8.0, "out_s": 10.0, "duration_s": 2.0}},
        ],
        "acceptance_plan": {
            "hard_checks": [
                {"id": "duration", "op": "between", "value": [9.75, 10.25]},
                {"id": "frames", "op": "between", "value": [234, 246]},
                {"id": "resolution", "op": "min_width_height", "value": [3840, 2160]},
            ],
            "segment_checks": [
                {"shot_id": "sh01", "window": [0.0, 5.0], "design_checks": []},
                {"shot_id": "sh02", "window": [5.0, 8.0], "design_checks": [
                    {"metric": "face_detected_ratio", "op": ">=", "value": 0.8}
                ]},
            ],
            "cut_check": {"expected_cuts_s": [5.0, 8.0], "min_cuts": 2},
            "prompt_reconciliation": [
                {"id": "P03_10s", "requirement": "10s"},
                {"id": "P10_three_shots", "requirement": "three shots"},
                {"id": "P09_no_mouth", "requirement": "no lip movement"},
            ],
        },
    }
    out = tmp_path / "projected-sh02.spec.json"
    projected = studio_mod._project_spec_for_shot(spec, "sh02", 3.0, out)
    assert projected is not None
    assert out.is_file()
    assert len(projected["shots"]) == 1
    assert projected["shots"][0]["timecode"] == {"in_s": 0.0, "out_s": 3.0, "duration_s": 3.0}
    plan = projected["acceptance_plan"]
    assert plan["hard_checks"][0]["value"] == [2.75, 3.25]
    assert plan["hard_checks"][1]["value"] == [69, 75]
    assert plan["hard_checks"][2]["value"] == [3840, 2160]
    assert [item["shot_id"] for item in plan["segment_checks"]] == ["sh02"]
    assert plan["segment_checks"][0]["window"] == [0.0, 3.0]
    assert plan["cut_check"]["min_cuts"] == 0
    assert [item["id"] for item in plan["prompt_reconciliation"]] == ["P09_no_mouth"]
    assert projected["projection"]["mode"] == "shot_projection"
    # 原 spec 不被就地修改
    assert len(spec["shots"]) == 3
    assert spec["acceptance_plan"]["hard_checks"][0]["value"] == [9.75, 10.25]


@pytest.mark.asyncio
async def test_crop_disposition_returns_derived_asset(tmp_path: Path):
    """crop 的返回体里 `asset` 必须是派生片，不是原片。

    这个契约被前端用来刷新资产卡片：返回原片会让「裁切后」的卡片显示成「未裁切」，
    也会让调用方拿原片去抽首帧（曾经真的发生过）。
    """
    import subprocess

    from starlette.applications import Starlette

    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    pid = project["id"]
    assets_dir = store.assets_dir(pid)
    assets_dir.mkdir(parents=True, exist_ok=True)
    source = assets_dir / "as_src.mp4"
    subprocess.run(
        ["ffmpeg", "-y", "-loglevel", "error", "-f", "lavfi", "-i",
         "testsrc=size=320x180:rate=24:duration=2", "-c:v", "libx264",
         "-pix_fmt", "yuv420p", str(source)],
        check=True,
    )
    project["assets"] = [
        {
            "id": "as_src",
            "kind": "video",
            "name": source.name,
            "relPath": f"{pid}/assets/{source.name}",
            "bytes": source.stat().st_size,
            "width": 320,
            "height": 180,
            "durationSec": 2.0,
            "createdAt": "2026-11-15T19:00:00+0800",
            "origin": "generation",
            "tags": [],
            "text": "",
            "lineage": {"shotId": "sh_1", "jobId": "jb_1"},
        }
    ]
    store.save(project)

    app = Starlette()
    studio_mod.register_studio_routes(app, store=store)

    transport = httpx.ASGITransport(app=app)
    async with httpx.AsyncClient(transport=transport, base_url="http://t") as client:
        resp = await client.post(
            f"/api/studio/projects/{pid}/assets/as_src/disposition",
            json={"action": "crop", "fromSec": 0.0, "targetSec": 1.0},
        )

    assert resp.status_code == 201, resp.text
    body = resp.json()
    assert body["asset"]["id"] != "as_src"
    assert body["asset"]["origin"] == "trim"
    assert body["asset"]["lineage"]["parentAssetId"] == "as_src"
    assert body["asset"]["durationSec"] == pytest.approx(1.0, abs=0.06)
    # 原片保留，且记下派生 id
    assert body["sourceAsset"]["id"] == "as_src"
    assert body["sourceAsset"]["disposition"]["derivedAssetId"] == body["asset"]["id"]
    saved = store.load(pid)
    assert {a["id"] for a in saved["assets"]} == {"as_src", body["asset"]["id"]}


@pytest.mark.parametrize("interrupted_status", ["queued", "running"])
def test_recover_interrupted_jobs_is_one_time_and_pure_load_stays_read_only(
    tmp_path: Path, interrupted_status: str
):
    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    pid = project["id"]
    project["jobs"] = [
        {
            "id": "jb_lost",
            "shotId": "sh_1",
            "status": interrupted_status,
            "attempts": 1,
            "createdAt": studio_mod._now_iso(),
            "updatedAt": studio_mod._now_iso(),
            "log": [],
        }
    ]
    project["shots"][0]["status"] = "generating"
    project["workflow"] = {
        "nodes": [
            {
                "id": "wf_generate",
                "kind": "generate",
                "shotId": "sh_1",
                "status": "running",
            }
        ],
        "edges": [],
    }
    store.save(project)

    project_path = store.project_path(pid)
    before_load = project_path.read_bytes()
    assert store.load(pid)["jobs"][0]["status"] == interrupted_status
    assert project_path.read_bytes() == before_load

    assert studio_mod.recover_interrupted_jobs(store) == 1
    recovered = store.load(pid)
    assert recovered["revision"] == project["revision"] + 1
    assert recovered["jobs"][0]["status"] == "interrupted"
    assert recovered["jobs"][0]["errorCode"] == "JOB_INTERRUPTED"
    assert recovered["jobs"][0]["log"][-1]["message"] == "进程重启：任务已中断，可重试"
    assert recovered["shots"][0]["status"] == "failed"
    assert recovered["workflow"]["nodes"][0]["status"] == "failed"
    assert recovered["workflow"]["nodes"][0]["error"] == "JOB_INTERRUPTED"

    snapshot = json.dumps(recovered, ensure_ascii=False, sort_keys=True)
    assert studio_mod.recover_interrupted_jobs(store) == 0
    assert json.dumps(store.load(pid), ensure_ascii=False, sort_keys=True) == snapshot

    project["jobs"] = [{"id": "jb_live", "shotId": "sh_1", "status": "running"}]
    store.save(project)
    before_load = project_path.read_bytes()
    assert store.load(pid)["jobs"][0]["status"] == "running"
    assert project_path.read_bytes() == before_load


@pytest.mark.asyncio
async def test_register_studio_routes_recovers_jobs_synchronously_in_running_loop(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    pid = project["id"]
    project["jobs"] = [
        {"id": "jb_queued", "shotId": "sh_1", "status": "queued", "log": []},
        {"id": "jb_running", "shotId": "sh_1", "status": "running", "log": []},
    ]
    store.save(project)

    app = Starlette()
    studio_mod.register_studio_routes(app, store=store)

    # 注册函数返回时（尚未 await）就必须已恢复；运行中的事件循环也证明没有嵌套 asyncio.run。
    recovered = store.load(pid)
    assert [job["status"] for job in recovered["jobs"]] == ["interrupted", "interrupted"]
    assert recovered["revision"] == project["revision"] + 1
    assert recovered["shots"][0]["status"] == "failed"


def test_recover_interrupted_jobs_skips_bad_json_and_invalid_project_id(tmp_path: Path, caplog):
    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    project["jobs"] = [{"id": "jb_queued", "shotId": "sh_1", "status": "queued", "log": []}]
    store.save(project)
    bad_json = store.projects / "st_deadbeef.json"
    bad_json.write_text("{broken", encoding="utf-8")
    invalid_id = store.projects / "st_not-hex.json"
    invalid_id.write_text(
        json.dumps({"id": "st_not-hex", "jobs": [{"status": "queued"}]}),
        encoding="utf-8",
    )
    snapshots = {path: path.read_bytes() for path in (bad_json, invalid_id)}

    with caplog.at_level("WARNING", logger=studio_mod.__name__):
        assert studio_mod.recover_interrupted_jobs(store) == 1

    assert store.load(project["id"])["jobs"][0]["status"] == "interrupted"
    assert {path: path.read_bytes() for path in snapshots} == snapshots
    recovery_warnings = [
        record for record in caplog.records if "interrupted job recovery" in record.getMessage()
    ]
    assert len(recovery_warnings) == 2
    recovery_messages = [record.getMessage() for record in recovery_warnings]
    assert any(bad_json.name in message for message in recovery_messages)
    assert any(invalid_id.name in message for message in recovery_messages)


def test_recover_interrupted_jobs_skips_non_object_project(tmp_path: Path, caplog):
    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    project["jobs"] = [{"id": "jb_queued", "shotId": "sh_1", "status": "queued", "log": []}]
    store.save(project)
    malformed = store.projects / "st_deadbeef.json"
    malformed.write_text("[]", encoding="utf-8")
    snapshot = malformed.read_bytes()

    with caplog.at_level("WARNING", logger=studio_mod.__name__):
        assert studio_mod.recover_interrupted_jobs(store) == 1

    assert store.load(project["id"])["jobs"][0]["status"] == "interrupted"
    assert malformed.read_bytes() == snapshot
    assert any(
        "interrupted job recovery" in record.getMessage() and malformed.name in record.getMessage()
        for record in caplog.records
    )
    with pytest.raises(studio_mod.StudioValidationError, match="JSON object"):
        store.load(malformed.stem)


def test_list_projects_skips_non_object_project(tmp_path: Path, caplog):
    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    malformed = store.projects / "st_deadbeef.json"
    malformed.write_text("[]", encoding="utf-8")
    snapshot = malformed.read_bytes()

    with caplog.at_level("WARNING", logger=studio_mod.__name__):
        listed = store.list_projects()

    assert [item["id"] for item in listed] == [project["id"]]
    assert malformed.read_bytes() == snapshot
    assert any(
        "项目文件读取失败" in record.getMessage() and malformed.name in record.getMessage()
        for record in caplog.records
    )


def _project_with_asset(store: StudioStore, asset: dict, project: dict) -> dict:
    project["assets"] = [asset]
    return store.save(project)


@pytest.mark.asyncio
@pytest.mark.parametrize(
    ("route", "payload", "rel_suffix"),
    [
        (
            "disposition",
            {"action": "crop", "fromSec": 0.0, "targetSec": 1.0},
            "../../../outside.mp4",
        ),
        ("frame", {"shotId": "sh_1", "atSec": 0.0}, "../../../outside.mp4"),
        (
            "assemble",
            {"items": [{"shotId": "sh_1", "assetId": "as_escape"}]},
            "../outside.mp4",
        ),
    ],
    ids=["crop", "frame", "assemble"],
)
async def test_asset_processing_rejects_relpath_escape(
    tmp_path: Path, monkeypatch, route: str, payload: dict, rel_suffix: str
):
    """篡改 relPath 不得把 assets 外的文件交给 ffmpeg 或拼片。"""
    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    pid = project["id"]
    outside = (
        store.projects / pid / "outside.mp4"
        if route == "assemble"
        else tmp_path / "outside.mp4"
    )
    outside.write_bytes(b"outside-secret")
    _project_with_asset(
        store,
        {
            "id": "as_escape",
            "kind": "video",
            "name": outside.name,
            "relPath": f"{pid}/assets/{rel_suffix}",
            "durationSec": 10.0,
            "lineage": {"shotId": "sh_1"},
        },
        project,
    )
    ffmpeg_sources: list[Path] = []

    def fake_ffmpeg(source: Path, target: Path, *_args):
        ffmpeg_sources.append(source)
        target.write_bytes(b"derived")
        return None

    monkeypatch.setattr(studio_mod, "_ffmpeg_crop", fake_ffmpeg)
    monkeypatch.setattr(studio_mod, "_ffmpeg_frame", fake_ffmpeg)
    monkeypatch.setattr(studio_mod, "_ffmpeg_concat", fake_ffmpeg)
    monkeypatch.setattr(studio_mod, "_probe_media", lambda _path: {})
    app = Starlette()
    studio_mod.register_studio_routes(app, store=store)
    endpoint = (
        f"/api/studio/projects/{pid}/assemble"
        if route == "assemble"
        else f"/api/studio/projects/{pid}/assets/as_escape/{route}"
    )

    async with httpx.AsyncClient(
        transport=httpx.ASGITransport(app=app), base_url="http://t"
    ) as client:
        resp = await client.post(endpoint, json=payload)

    assert resp.status_code == 400, resp.text
    assert resp.json()["error"] == "资产路径非法"
    assert ffmpeg_sources == []


@pytest.mark.asyncio
async def test_media_get_rejects_relpath_escape_and_serves_project_asset(tmp_path: Path):
    store = StudioStore(tmp_path)
    pid = _project_with_shot(store)["id"]
    outside = tmp_path / "outside.mp4"
    outside.write_bytes(b"outside-secret")
    safe = store.assets_dir(pid) / "as_safe.mp4"
    safe.write_bytes(b"safe-video")
    project = store.load(pid)
    project["assets"] = [
        {
            "id": "as_escape",
            "kind": "video",
            "relPath": f"{pid}/assets/../../../outside.mp4",
        },
        {
            "id": "as_safe",
            "kind": "video",
            "relPath": f"{pid}/assets/{safe.name}",
        },
    ]
    store.save(project)
    app = Starlette()
    studio_mod.register_studio_routes(app, store=store)

    async with httpx.AsyncClient(
        transport=httpx.ASGITransport(app=app), base_url="http://t"
    ) as client:
        escaped = await client.get(f"/api/studio/media/{pid}/as_escape")
        valid = await client.get(f"/api/studio/media/{pid}/as_safe")
        unknown = await client.get(f"/api/studio/media/{pid}/as_unknown")

    assert escaped.status_code == 400
    assert valid.status_code == 200 and valid.content == b"safe-video"
    assert unknown.status_code == 404


@pytest.mark.asyncio
async def test_review_rejects_relpath_escape_before_running_kit(
    tmp_path: Path, monkeypatch
):
    import subprocess

    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    pid = project["id"]
    outside = tmp_path / "outside.mp4"
    outside.write_bytes(b"outside-secret")
    _project_with_asset(
        store,
        {
            "id": "as_escape",
            "kind": "video",
            "relPath": f"{pid}/assets/../../../outside.mp4",
            "lineage": {"shotId": "sh_1"},
        },
        project,
    )
    kit_dir = tmp_path / "review-kit"
    kit_dir.mkdir()
    kit_script = kit_dir / "review_kit.py"
    kit_script.write_text("# fixture\n", encoding="utf-8")
    spec = tmp_path / "spec.json"
    spec.write_text("{}", encoding="utf-8")
    monkeypatch.setattr(studio_mod, "review_kit_paths", lambda: (kit_dir, kit_script))
    kit_calls = []

    def fake_run(cmd, **_kwargs):
        kit_calls.append(cmd)
        return subprocess.CompletedProcess(cmd, 1, "", "refused")

    monkeypatch.setattr(studio_mod.subprocess, "run", fake_run)
    await studio_mod.StudioReview(store)._run(pid, "as_escape", "rv_escape", str(spec))

    assert kit_calls == []
    review = store.load(pid)["assets"][0]["review"]
    assert review["status"] == "failed"
    assert review["error"] == "资产路径非法"


def test_first_frame_data_uri_rejects_relpath_escape(tmp_path: Path, monkeypatch):
    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    pid = project["id"]
    outside = tmp_path / "outside.png"
    outside.write_bytes(b"outside-secret")
    project["assets"] = [
        {
            "id": "as_escape",
            "kind": "image",
            "relPath": f"{pid}/assets/../../../outside.png",
        }
    ]
    shot = project["shots"][0]
    shot["firstFrameAssetId"] = "as_escape"
    shot["firstFrameMode"] = "explicit"
    monkeypatch.setattr(studio_mod, "studio_root", lambda: tmp_path)

    assert studio_mod._first_frame_data_uri(project, shot) is None


def test_first_frame_data_uri_reads_project_asset(tmp_path: Path, monkeypatch):
    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    pid = project["id"]
    frame = store.assets_dir(pid) / "as_frame.png"
    frame.write_bytes(b"\x89PNG\r\n\x1a\n")
    project["assets"] = [
        {
            "id": "as_frame",
            "kind": "image",
            "relPath": f"{pid}/assets/{frame.name}",
        }
    ]
    shot = project["shots"][0]
    shot["firstFrameAssetId"] = "as_frame"
    shot["firstFrameMode"] = "explicit"
    project["jobs"] = [{"id": "jb_frame", "status": "running"}]
    store.save(project)
    monkeypatch.setattr(studio_mod, "studio_root", lambda: tmp_path)

    assert studio_mod._first_frame_data_uri(project, shot) == (
        "data:image/png;base64,iVBORw0KGgo="
    )
    assert store.load(pid)["jobs"][0]["status"] == "running"


@pytest.mark.asyncio
@pytest.mark.parametrize(
    ("route", "payload", "patched"),
    [
        (
            "disposition",
            {"action": "crop", "fromSec": 0.0, "targetSec": 1.0},
            "_ffmpeg_crop",
        ),
        ("frame", {"shotId": "sh_1", "atSec": 0.0}, "_ffmpeg_frame"),
        (
            "assemble",
            {"items": [{"shotId": "sh_1", "assetId": "as_src"}]},
            "_ffmpeg_concat",
        ),
    ],
)
async def test_ffmpeg_runs_off_the_event_loop(
    tmp_path: Path, monkeypatch, route: str, payload: dict, patched: str
):
    """ffmpeg 是同步 subprocess：必须放到线程里跑，否则它跑多久事件循环就卡多久。"""
    import asyncio
    import threading

    store = StudioStore(tmp_path)
    project = _project_with_shot(store)
    pid = project["id"]
    assets_dir = store.assets_dir(pid)
    assets_dir.mkdir(parents=True, exist_ok=True)
    source = assets_dir / "as_src.mp4"
    source.write_bytes(b"fake-video")
    _project_with_asset(
        store,
        {
            "id": "as_src",
            "kind": "video",
            "name": source.name,
            "relPath": f"{pid}/assets/{source.name}",
            "durationSec": 10.0,
            "lineage": {"shotId": "sh_1"},
        },
        project,
    )

    loop_alive = threading.Event()
    observed: dict[str, bool] = {}

    async def _signal_loop_alive() -> None:
        await asyncio.sleep(0.05)
        loop_alive.set()

    def blocking_ffmpeg(*args):
        # 只有事件循环还在转，这个等待才可能被别人 set；同步直调时它必然超时。
        observed["loop_alive_during_ffmpeg"] = loop_alive.wait(5)
        args[1].write_bytes(b"derived")
        return None

    monkeypatch.setattr(studio_mod, patched, blocking_ffmpeg)
    monkeypatch.setattr(studio_mod, "_probe_media", lambda _path: {})
    app = Starlette()
    studio_mod.register_studio_routes(app, store=store)
    endpoint = (
        f"/api/studio/projects/{pid}/assemble"
        if route == "assemble"
        else f"/api/studio/projects/{pid}/assets/as_src/{route}"
    )

    async with httpx.AsyncClient(
        transport=httpx.ASGITransport(app=app), base_url="http://t"
    ) as client:
        alive_task = asyncio.create_task(_signal_loop_alive())
        response = await client.post(endpoint, json=payload)
        await asyncio.wait_for(alive_task, 5)

    assert response.status_code in (200, 201), response.text
    assert observed["loop_alive_during_ffmpeg"] is True

