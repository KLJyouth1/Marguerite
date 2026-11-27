"""制片台连续性契约：schema、引用完整性与首帧/转场规则。

这些用例只走纯数据校验，不依赖 ffmpeg / 网络。旧的「无 continuity 块」项目
必须继续通过校验，由 `continuityStatus=legacy` 如实标记，而不是伪造成已声明。
"""

from __future__ import annotations

from pathlib import Path

import pytest
import httpx
from starlette.applications import Starlette

from opensquilla.gateway import studio as studio_mod
from opensquilla.gateway.studio import (
    StudioGeneration,
    StudioStore,
    StudioValidationError,
    validate_project,
)


class _NoopRunner:
    def __init__(self) -> None:
        self.started: list[tuple[str, str]] = []

    def start(self, project_id: str, job_id: str) -> None:
        self.started.append((project_id, job_id))


def _shot(shot_id: str, index: int, location_id: str = "loc_room") -> dict:
    return {
        "id": shot_id,
        "sceneId": "sc_1",
        "index": index,
        "title": f"镜头 {index}",
        "durationSec": 10,
        "action": "她站在电台控制室里",
        "dialogue": "无口型、无对白",
        "audioNote": "房间底噪",
        "stage": {},
        "promptVersions": [],
        "status": "draft",
        "locationId": location_id,
        "firstFrameMode": "none",
        "audioPlan": {
            "ambience": "room tone",
            "dialogue": "none",
            "music": "none",
            "sfx": "none",
        },
        "audioStems": [
            {
                "id": f"stem_amb_{shot_id}",
                "track": "ambience",
                "status": "planned",
                "note": "房间底噪，待录/待生成",
            }
        ],
    }


def _project(store: StudioStore) -> dict:
    project = store.create("连续性契约用例")
    project["scenes"] = [
        {
            "id": "sc_1",
            "index": 1,
            "slug": "radio-room",
            "location": "电台控制室",
            "timeOfDay": "夜",
            "synopsis": "",
            "shotIds": ["sh_1", "sh_2"],
        }
    ]
    project["shots"] = [
        _shot("sh_1", 1),
        {
            **_shot("sh_2", 2),
            "transitionIn": {"type": "match_cut"},
            "firstFrameMode": "previous_last",
            "firstFrameAssetId": "as_frame",
        },
    ]
    project["assets"] = [
        {
            "id": "as_char",
            "kind": "image",
            "name": "char.png",
            "relPath": "char.png",
            "bytes": 1,
            "sha256": "x",
            "createdAt": "2026-11-23T10:00:00+0800",
            "origin": "upload",
            "tags": [],
            "text": "",
            "lineage": {},
            "role": "character",
            "subjectId": "char_shen",
        },
        {
            "id": "as_prop",
            "kind": "image",
            "name": "letter.png",
            "relPath": "letter.png",
            "bytes": 1,
            "sha256": "x",
            "createdAt": "2026-11-23T10:00:00+0800",
            "origin": "upload",
            "tags": [],
            "text": "",
            "lineage": {},
            "role": "prop",
            "subjectId": "prop_letter",
        },
        {
            "id": "as_loc",
            "kind": "image",
            "name": "room.png",
            "relPath": "room.png",
            "bytes": 1,
            "sha256": "x",
            "createdAt": "2026-11-23T10:00:00+0800",
            "origin": "upload",
            "tags": [],
            "text": "",
            "lineage": {},
            "role": "location",
            "subjectId": "loc_room",
        },
        {
            "id": "as_clip",
            "kind": "video",
            "name": "clip.mp4",
            "relPath": "clip.mp4",
            "bytes": 1,
            "sha256": "x",
            "createdAt": "2026-11-23T10:00:00+0800",
            "origin": "generation",
            "tags": [],
            "text": "",
            "lineage": {"shotId": "sh_1"},
            "role": "clip",
        },
        {
            "id": "as_frame",
            "kind": "image",
            "name": "frame.png",
            # 首帧要被真正读成 data URI，必须落在本项目的 assets 目录内：
            # StudioStore.asset_path 只接受 projects/<projectId>/assets/ 之下的相对路径。
            "relPath": f"{project['id']}/assets/frame.png",
            "bytes": 1,
            "sha256": "x",
            "createdAt": "2026-11-23T10:00:00+0800",
            "origin": "frame",
            "tags": ["first-frame"],
            "text": "",
            "lineage": {"shotId": "sh_2", "parentAssetId": "as_clip"},
            "role": "frame",
        },
    ]
    project["continuity"] = {
        "version": 1,
        "characters": [
            {
                "id": "char_shen",
                "name": "沈砚",
                "referenceAssetIds": ["as_char"],
            }
        ],
        "props": [
            {
                "id": "prop_letter",
                "name": "蜡封信",
                "referenceAssetIds": ["as_prop"],
                "states": [{"shotId": "sh_1", "state": "sealed"}],
                "custody": [{"shotId": "sh_1", "holder": "char_shen"}],
            }
        ],
        "locations": [
            {
                "id": "loc_room",
                "name": "电台控制室",
                "referenceAssetIds": ["as_loc"],
            }
        ],
    }
    return store.save(project)


def test_legacy_project_is_marked_not_rejected(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = store.create("旧项目")
    assert project["continuityStatus"] == "legacy"
    validate_project(project)  # 没有 continuity 块也必须继续可用

    saved = store.save(project)
    assert saved["continuityStatus"] == "legacy"
    assert store.load(project["id"])["continuityStatus"] == "legacy"


def test_legacy_project_with_audio_plan_is_not_blocked(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project.pop("continuity")
    project["continuityStatus"] = "legacy"
    project["shots"] = [_shot("sh_1", 1)]
    project["scenes"][0]["shotIds"] = ["sh_1"]
    shot = project["shots"][0]
    shot.pop("locationId")
    shot.pop("firstFrameMode")
    shot.pop("audioStems")
    for asset in project["assets"]:
        asset.pop("role", None)
        asset.pop("subjectId", None)
        asset.pop("continuityId", None)
    shot["audioPlan"] = {
        "ambience": "rain",
        "dialogue": "none",
        "music": "none",
        "sfx": "none",
    }
    validate_project(project)


def test_declared_continuity_passes_and_status_is_derived(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    validate_project(project)
    assert store.load(project["id"])["continuityStatus"] == "declared"


def test_spec_identity_policy_is_not_mislabeled_legacy(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = store.create("规格项目")
    project["spec"] = {"identityPolicy": {"lock": "character"}, "bible": {}}
    saved = store.save(project)
    assert saved["continuityStatus"] == "declared"
    validate_project(saved)


def test_declared_continuity_requires_reference_assets(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["continuity"]["characters"][0]["referenceAssetIds"] = []
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "参考资产" in str(exc.value)


def test_declared_continuity_requires_full_shot_coverage(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["shots"][0].pop("audioPlan")
    project["shots"][0].pop("firstFrameMode")
    project["shots"][1].pop("transitionIn")
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    message = str(exc.value)
    assert "audioPlan" in message
    assert "firstFrameMode" in message
    assert "transitionIn" in message


def test_audio_stem_ready_requires_audio_asset(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["shots"][0]["audioStems"][0]["status"] = "ready"
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "必须给 assetId" in str(exc.value)


def test_audio_stem_ready_rejects_non_audio_asset(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["shots"][0]["audioStems"][0].update(
        {"status": "ready", "assetId": "as_frame"}
    )
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "必须是音频资产" in str(exc.value)


def test_audio_plan_stem_reference_must_exist(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["shots"][0]["audioPlan"]["ambience"] = {"stemId": "stem_ghost"}
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "指向不存在的 stem" in str(exc.value)


def test_declared_non_none_audio_requires_stem(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["shots"][0].pop("audioStems")
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "必须有一个 audioStems" in str(exc.value)


def test_audio_stem_ready_with_real_audio_asset_passes(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["assets"].append(
        {
            "id": "as_audio",
            "kind": "audio",
            "role": "audio",
            "name": "rain.wav",
            "relPath": "rain.wav",
            "bytes": 1,
            "sha256": "x",
            "createdAt": "2026-11-23T10:00:00+0800",
            "origin": "upload",
            "tags": [],
            "text": "",
            "lineage": {"shotId": "sh_1"},
        }
    )
    stem = project["shots"][0]["audioStems"][0]
    stem.update({"status": "ready", "assetId": "as_audio"})
    project["shots"][0]["audioPlan"]["ambience"] = {"stemId": stem["id"]}
    validate_project(project)


def test_audio_stem_planned_cannot_bind_asset(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["shots"][0]["audioStems"][0]["assetId"] = "as_frame"
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "status=planned" in str(exc.value)


def test_first_frame_none_rejects_asset(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["shots"][0]["firstFrameAssetId"] = "as_frame"
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "firstFrameMode=none" in str(exc.value)


def test_previous_last_requires_frame_asset(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["shots"][1].pop("firstFrameAssetId")
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "先抽上一镜末帧" in str(exc.value)


def test_first_frame_data_uri_honors_none_mode(tmp_path: Path, monkeypatch: pytest.MonkeyPatch):
    store = StudioStore(tmp_path)
    project = _project(store)
    frame_path = store.assets_dir(project["id"]) / "frame.png"
    frame_path.parent.mkdir(parents=True, exist_ok=True)
    frame_path.write_bytes(b"\x89PNG\r\n\x1a\n")
    monkeypatch.setattr(studio_mod, "studio_root", lambda: tmp_path)
    shot = project["shots"][1]
    assert studio_mod._first_frame_data_uri(project, shot) == (
        "data:image/png;base64,iVBORw0KGgo="
    )
    shot["firstFrameMode"] = "none"
    assert studio_mod._first_frame_data_uri(project, shot) is None
    # 资产不在本项目的 assets 目录内时不读（越界的 relPath 一律按读不到处理）。
    shot["firstFrameMode"] = "previous_last"
    shot["firstFrameAssetId"] = "as_char"
    assert studio_mod._first_frame_data_uri(project, shot) is None


def test_validate_rejects_unknown_subject(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["assets"][0]["subjectId"] = "char_ghost"
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "subjectId" in str(exc.value)


def test_validate_rejects_role_kind_mismatch(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["assets"][3]["kind"] = "image"  # role=clip 只接受 video
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "role=clip" in str(exc.value)


def test_validate_rejects_dangling_reference_asset(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["continuity"]["characters"][0]["referenceAssetIds"] = ["as_ghost"]
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "as_ghost" in str(exc.value)


def test_previous_last_requires_match_cut(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["shots"][1]["transitionIn"] = {"type": "cut"}
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "previous_last" in str(exc.value)


def test_match_cut_cannot_cross_location(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["continuity"]["locations"].append(
        {"id": "loc_alley", "name": "窄巷", "referenceAssetIds": []}
    )
    project["shots"][1]["locationId"] = "loc_alley"
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "跨地点" in str(exc.value)


def test_prop_terminal_state_cannot_return_to_intact(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["continuity"]["props"][0]["states"] = [
        {"shotId": "sh_1", "state": "torn"},
        {"shotId": "sh_2", "state": "sealed"},
    ]
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "不能倒退" in str(exc.value)


def test_audio_plan_rejects_unknown_track(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["shots"][0]["audioPlan"] = {"ambience": "rain", "foley": "steps"}
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "未知轨" in str(exc.value)


def _with_prompt(project: dict) -> dict:
    project["shots"][0]["promptVersions"] = [
        {
            "id": "pv_1",
            "version": 1,
            "text": "medium shot, room tone, no dialogue",
            "lang": "en",
            "params": {},
            "compiledAt": "2026-11-23T10:00:00+0800",
        }
    ]
    return project


def _client(store: StudioStore, runner: _NoopRunner):
    app = Starlette()
    studio_mod.register_studio_routes(app, store=store, generation=runner)
    return httpx.AsyncClient(transport=httpx.ASGITransport(app=app), base_url="http://t")


@pytest.mark.asyncio
async def test_first_frame_endpoint_round_trips_mode(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    store.save(project)
    async with _client(store, _NoopRunner()) as client:
        url = f"/api/studio/projects/{project['id']}/assets/as_loc/first-frame"
        response = await client.post(url, json={"shotId": "sh_1"})
        assert response.status_code == 200, response.text
        saved = store.load(project["id"])
        shot = next(item for item in saved["shots"] if item["id"] == "sh_1")
        assert shot["firstFrameAssetId"] == "as_loc"
        assert shot["firstFrameMode"] == "explicit"

        response = await client.post(url, json={"shotId": "sh_1", "clear": True})
        assert response.status_code == 200, response.text
        saved = store.load(project["id"])
        shot = next(item for item in saved["shots"] if item["id"] == "sh_1")
        assert "firstFrameAssetId" not in shot
        assert shot["firstFrameMode"] == "none"


async def test_create_job_carries_explicit_first_frame(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _with_prompt(_project(store))
    project["shots"][0]["firstFrameMode"] = "explicit"
    project["shots"][0]["firstFrameAssetId"] = "as_loc"
    store.save(project)
    runner = _NoopRunner()

    async with _client(store, runner) as client:
        resp = await client.post(
            f"/api/studio/projects/{project['id']}/jobs",
            json={"shotId": "sh_1", "promptVersionId": "pv_1"},
        )

    assert resp.status_code == 202, resp.text
    assert resp.json()["job"]["firstFrameAssetId"] == "as_loc"
    assert len(runner.started) == 1


async def test_create_job_blocks_invalid_continuity(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _with_prompt(_project(store))
    project["shots"][0]["locationId"] = "loc_missing"
    store.save(project)
    runner = _NoopRunner()

    async with _client(store, runner) as client:
        resp = await client.post(
            f"/api/studio/projects/{project['id']}/jobs",
            json={"shotId": "sh_1", "promptVersionId": "pv_1"},
        )

    assert resp.status_code == 400, resp.text
    assert "locationId" in resp.text
    assert runner.started == []
    saved = store.load(project["id"])
    assert saved["jobs"] == []
    assert saved["shots"][0]["status"] == "draft"


@pytest.mark.asyncio
async def test_create_job_accepts_legacy_project(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = store.create("legacy job")
    project["scenes"] = [{"id": "sc_1", "index": 1, "shotIds": ["sh_1"]}]
    project["shots"] = [
        {
            "id": "sh_1",
            "sceneId": "sc_1",
            "index": 1,
            "title": "旧镜头",
            "stage": {},
            "promptVersions": [],
            "status": "draft",
        }
    ]
    _with_prompt(project)
    store.save(project)
    runner = _NoopRunner()

    async with _client(store, runner) as client:
        resp = await client.post(
            f"/api/studio/projects/{project['id']}/jobs",
            json={"shotId": "sh_1", "promptVersionId": "pv_1"},
        )

    assert resp.status_code == 202, resp.text
    assert len(runner.started) == 1
    assert store.load(project["id"])["jobs"][0]["status"] == "queued"
    assert store.load(project["id"])["jobs"][0]["firstFrameAssetId"] is None


@pytest.mark.asyncio
async def test_retry_job_blocks_invalid_continuity(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _with_prompt(_project(store))
    store.save(project)
    runner = _NoopRunner()

    async with _client(store, runner) as client:
        created = await client.post(
            f"/api/studio/projects/{project['id']}/jobs",
            json={"shotId": "sh_1", "promptVersionId": "pv_1"},
        )
        assert created.status_code == 202, created.text
        job_id = created.json()["job"]["id"]

        invalid = store.load(project["id"])
        invalid["shots"][0]["locationId"] = "loc_missing"
        store.save(invalid)

        retried = await client.post(
            f"/api/studio/jobs/{job_id}/retry",
            params={"projectId": project["id"]},
        )

    assert retried.status_code == 400, retried.text
    assert "locationId" in retried.text
    assert len(store.load(project["id"])["jobs"]) == 1
    assert len(runner.started) == 1


@pytest.mark.asyncio
async def test_runner_fails_invalid_project_before_provider(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _with_prompt(_project(store))
    project["jobs"] = [
        {
            "id": "jb_bad",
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
    project["shots"][0]["locationId"] = "loc_missing"
    store.save(project)

    await StudioGeneration(store)._run(project["id"], "jb_bad")

    job = store.load(project["id"])["jobs"][0]
    assert job["status"] == "failed"
    assert job["errorCode"] == "PROJECT_INVALID"
    assert "locationId" in job["errorMessage"]
    assert store.load(project["id"])["shots"][0]["status"] == "failed"
