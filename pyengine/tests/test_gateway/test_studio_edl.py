"""Task 10：统一 EDL 迁移、前后端同口径校验与 PUT revision 乐观锁。"""

# WALLCLOCK-OK: 时长断言来自固定 EDL 夹具（0/10、1/4/3 等确定性值），不是墙钟竞速。

from __future__ import annotations

import copy
import json
from pathlib import Path

import httpx
import pytest
from starlette.applications import Starlette

from opensquilla.gateway import studio as studio_mod
from opensquilla.gateway import studio_edl
from opensquilla.gateway.studio import StudioStore, StudioValidationError, validate_project

PID = "st_ed100001"


def _asset(asset_id: str, shot_id: str, kind: str = "video", duration: float = 10) -> dict:
    return {
        "id": asset_id,
        "kind": kind,
        "name": f"{asset_id}.media",
        "relPath": f"{PID}/assets/{asset_id}.bin",
        "bytes": 1,
        "sha256": "x",
        "durationSec": duration,
        "createdAt": "2026-12-01T00:00:00+0000",
        "origin": "generation",
        "tags": [],
        "text": "",
        "lineage": {"shotId": shot_id},
    }


def _project(*, schema_version: int = 2, with_sequence: bool = True) -> dict:
    shots = [
        {
            "id": "sh_1", "sceneId": "sc_1", "index": 1, "title": "一",
            "durationSec": 4, "stage": {}, "promptVersions": [],
            "selectedClipAssetId": "as_a",
        },
        {
            "id": "sh_2", "sceneId": "sc_1", "index": 2, "title": "二",
            "durationSec": 3, "stage": {}, "promptVersions": [],
            "selectedClipAssetId": "as_b",
        },
    ]
    project = {
        "schemaVersion": schema_version,
        "id": PID,
        "title": "EDL",
        "revision": 4,
        "createdAt": "2026-12-01T00:00:00+0000",
        "updatedAt": "2026-12-01T00:00:00+0000",
        "brief": {"logline": "", "genre": "", "style": "", "aspectRatio": "16:9", "language": "en"},
        "scenes": [{"id": "sc_1", "index": 1, "slug": "s", "shotIds": ["sh_1", "sh_2"]}],
        "shots": shots,
        "assets": [
            _asset("as_a", "sh_1"),
            _asset("as_b", "sh_2"),
            _asset("as_audio", "", kind="audio", duration=20),
        ],
        "jobs": [],
        "canvas": {"nodes": [], "viewport": {"x": 0, "y": 0, "zoom": 1}},
        "workflow": {"nodes": [], "edges": []},
    }
    if with_sequence:
        project["sequence"] = {
            "id": "seq_main",
            "version": 1,
            "fps": 24,
            "timeUnit": "seconds",
            "tracks": [
                {"id": "video", "kind": "video", "index": 0, "clips": [_clip()]},
                {"id": "audio", "kind": "audio", "index": 1, "clips": []},
            ],
        }
    return project


def _clip(**overrides) -> dict:
    clip = {
        "id": "clip_1",
        "assetId": "as_a",
        "shotId": "sh_1",
        "track": "video",
        "sourceIn": 1,
        "sourceOut": 4,
        "timelineStart": 0,
        "duration": 3,
        "enabled": True,
        "volume": 0.8,
        "muted": False,
    }
    clip.update(overrides)
    return clip


def _store(tmp_path: Path, project: dict | None = None) -> StudioStore:
    store = StudioStore(tmp_path)
    (store.projects / PID / "assets").mkdir(parents=True, exist_ok=True)
    for asset in (project or _project())["assets"]:
        (store.projects / asset["relPath"]).write_bytes(b"media")
    # 测试媒体内容不需要可解码；这些用例只检查存在性，不调用 ffmpeg。
    store.save(project or _project())
    return store


def _client(store: StudioStore):
    app = Starlette()
    studio_mod.register_studio_routes(app, store=store)
    return httpx.AsyncClient(transport=httpx.ASGITransport(app=app), base_url="http://t")


def _put_body(project: dict, base_revision: int = 5) -> dict:
    body = copy.deepcopy(project)
    body["revision"] = base_revision
    body["baseRevision"] = base_revision
    return body


def test_v1_migration_preserves_selection_candidates_and_lineage(tmp_path: Path):
    raw = _project(schema_version=1, with_sequence=False)
    store = _store(tmp_path, raw)
    path = store.project_path(PID)
    # _store 的 save 会升级；另写回 v1 原始 JSON 验证 GET 的只读内存迁移。
    path.write_text(json.dumps(raw, ensure_ascii=False), encoding="utf-8")
    before = path.read_bytes()

    loaded = store.load(PID)
    clips = [clip for _, clip, _ in studio_edl.all_clips(loaded["sequence"])]
    assert [(clip["assetId"], clip["shotId"]) for clip in clips] == [("as_a", "sh_1"), ("as_b", "sh_2")]
    assert [(clip["timelineStart"], clip["duration"]) for clip in clips] == [(0, 10), (10, 10)]
    assert loaded["shots"][0]["selectedClipAssetId"] == "as_a"
    assert {asset["id"] for asset in loaded["assets"]} == {"as_a", "as_b", "as_audio"}
    assert loaded["assets"][0]["lineage"] == {"shotId": "sh_1"}
    assert path.read_bytes() == before  # GET/load 不重写旧文件、不推进 revision

    validate_project(loaded)


def test_explicit_selected_clip_without_lineage_shot_is_migrated():
    project = _project(with_sequence=False)
    project["assets"][0]["lineage"] = {}
    sequence = studio_edl.legacy_sequence(project["assets"], project["shots"][:1])
    clips = [clip for _, clip, _ in studio_edl.all_clips(sequence)]
    assert [clip["assetId"] for clip in clips] == ["as_a"]


def test_missing_selected_clip_falls_back_to_legacy_candidate_and_no_fabricated_clip():
    project = _project(with_sequence=False)
    project["shots"][0]["selectedClipAssetId"] = "as_ghost"
    project["shots"][1]["id"] = "sh_empty"
    project["shots"][1].pop("selectedClipAssetId", None)
    sequence = studio_edl.legacy_sequence(project["assets"], project["shots"])
    clips = [clip for _, clip, _ in studio_edl.all_clips(sequence)]
    assert [(clip["shotId"], clip["assetId"]) for clip in clips] == [("sh_1", "as_a")]


def test_flat_frames_and_edl_alias_normalize_to_seconds():
    project = _project(with_sequence=False)
    project["edl"] = {
        "fps": 24,
        "timeUnit": "frames",
        "clips": [_clip(sourceIn=24, sourceOut=96, timelineStart=0, duration=72)],
    }
    normalized = studio_edl.normalize_project_sequence(project)
    assert normalized["timeUnit"] == "seconds"
    clip = normalized["tracks"][0]["clips"][0]
    assert (clip["sourceIn"], clip["sourceOut"], clip["duration"]) == (1, 4, 3)
    assert "edl" not in project


@pytest.mark.parametrize(
    ("patch", "code"),
    [
        ({"assetId": "as_ghost"}, "EDL_ASSET_UNKNOWN"),
        ({"track": "v99"}, "EDL_TRACK_INVALID"),
        ({"shotId": "sh_ghost"}, "EDL_SHOT_UNKNOWN"),
        ({"sourceIn": 4, "sourceOut": 4}, "EDL_SOURCE_RANGE_INVALID"),
        ({"sourceIn": 9, "sourceOut": 11, "duration": 2}, "EDL_SOURCE_OUT_OF_BOUNDS"),
        ({"timelineStart": -1}, "EDL_TIMELINE_START_INVALID"),
        ({"duration": -1, "sourceOut": 2}, "EDL_DURATION_NEGATIVE"),
        ({"duration": 2}, "EDL_DURATION_MISMATCH"),
        ({"volume": 2}, "EDL_VOLUME_INVALID"),
        ({"transition": {"type": "spin"}}, "EDL_TRANSITION_INVALID"),
    ],
)
def test_invalid_edl_has_field_errors(tmp_path: Path, patch: dict, code: str):
    project = _project()
    project["sequence"]["tracks"][0]["clips"] = [_clip(**patch)]
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert any(code in error for error in exc.value.errors), exc.value.errors


@pytest.mark.parametrize("raw_sequence", [
    {"tracks": "bad"},
    {"tracks": [{"id": "video", "kind": "video", "clips": "bad"}]},
    {"clips": "bad"},
])
def test_malformed_sequence_containers_are_not_lost_during_validation(raw_sequence):
    project = _project()
    project["sequence"] = raw_sequence
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert any("EDL_NORMALIZATION_INVALID" in error for error in exc.value.errors), exc.value.errors


@pytest.mark.parametrize(("raw_sequence", "code"), [
    ({"fps": 0, "tracks": []}, "EDL_FPS_INVALID"),
    ({"fps": "24", "tracks": []}, "EDL_FPS_INVALID"),
    ({"timeUnit": "milliseconds", "tracks": []}, "EDL_NORMALIZATION_INVALID"),
    ({"tracks": [{"id": "v1", "kind": "subtitle", "clips": []}]}, "EDL_TRACK_KIND_INVALID"),
    ({"fps": 0, "timeUnit": "frames", "clips": [_clip()]}, "EDL_FPS_INVALID"),
])
def test_invalid_sequence_metadata_is_not_whitewashed(raw_sequence, code):
    project = _project()
    project["sequence"] = raw_sequence
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert any(code in error for error in exc.value.errors), exc.value.errors


def test_empty_shell_edl_migrates_but_explicit_empty_tracks_stay_empty():
    project = _project(with_sequence=False)
    project["sequence"] = {"fps": 24}
    validate_project(project)
    clips = [clip for _, clip, _ in studio_edl.all_clips(project["sequence"])]
    assert [clip["assetId"] for clip in clips] == ["as_a", "as_b"]


def test_explicit_empty_sequence_does_not_remigrate_legacy_selected_clips():
    project = _project(with_sequence=False)
    project["sequence"] = {"tracks": [{"id": "video", "kind": "video", "clips": []}]}
    validate_project(project)
    clips = [clip for _, clip, _ in studio_edl.all_clips(project["sequence"])]
    assert clips == []


def test_duplicate_clip_id_overlap_and_av_track_rules(tmp_path: Path):
    duplicate = _project()
    duplicate["sequence"]["tracks"][0]["clips"] = [
        _clip(id="same"),
        _clip(id="same", timelineStart=20),
    ]
    with pytest.raises(StudioValidationError) as exc:
        validate_project(duplicate)
    assert any("EDL_CLIP_ID_DUPLICATE" in error for error in exc.value.errors)

    overlap = _project()
    overlap["sequence"]["tracks"][0]["clips"] = [
        _clip(id="c1"),
        _clip(id="c2", sourceIn=0, sourceOut=1, duration=1, timelineStart=2),
    ]
    with pytest.raises(StudioValidationError) as exc:
        validate_project(overlap)
    assert any("EDL_CLIP_OVERLAP" in error for error in exc.value.errors)

    av = _project()
    av["sequence"]["tracks"][1]["clips"] = [
        _clip(id="a1", assetId="as_audio", shotId=None, track="audio", sourceIn=0, sourceOut=3)
    ]
    validate_project(av)

    av["sequence"]["tracks"][1]["clips"][0]["assetId"] = "as_a"
    with pytest.raises(StudioValidationError) as exc:
        validate_project(av)
    assert any("EDL_TRACK_ASSET_KIND" in error for error in exc.value.errors)


def test_multiple_overlaps_after_long_clip_are_not_missed():
    project = _project()
    project["sequence"]["tracks"][0]["clips"] = [
        _clip(id="long", sourceIn=0, sourceOut=10, duration=10, timelineStart=0),
        _clip(id="inside", sourceIn=0, sourceOut=1, duration=1, timelineStart=9),
        _clip(id="short1", sourceIn=0, sourceOut=1, duration=1, timelineStart=10),
        _clip(id="short2", sourceIn=0, sourceOut=1, duration=1, timelineStart=10.5),
    ]
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    overlap_errors = [error for error in exc.value.errors if "EDL_CLIP_OVERLAP" in error]
    assert any("inside" in error and "long" in error for error in overlap_errors)
    assert any("short2" in error for error in overlap_errors)


def test_edl_cannot_reference_asset_from_another_project(tmp_path: Path):
    store = _store(tmp_path)
    other = store.create("other project")
    other["assets"] = [_asset("as_foreign", "sh_other")]
    store.save(other)
    project = store.load(PID)
    project["sequence"]["tracks"][0]["clips"][0]["assetId"] = "as_foreign"
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert any("EDL_ASSET_UNKNOWN" in error for error in exc.value.errors)


def test_project_without_schema_version_is_treated_as_v1(tmp_path: Path):
    project = _project(schema_version=1, with_sequence=False)
    project.pop("schemaVersion")
    validate_project(project)
    assert project["schemaVersion"] == 1


def test_missing_media_file_is_rejected_only_with_existence_check(tmp_path: Path):
    project = _project()
    validate_project(project)  # 元数据存在不等于文件检查；PUT 会传 media_exists。
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project, media_exists=lambda asset: False)
    assert any("EDL_MEDIA_MISSING" in error for error in exc.value.errors)


async def test_put_roundtrip_preserves_clip_fields_and_base_revision_not_persisted(tmp_path: Path):
    store = _store(tmp_path)
    current = store.load(PID)
    body = _put_body(current, current["revision"])
    body["sequence"]["tracks"][0]["clips"][0].update(
        {"sourceIn": 2, "sourceOut": 6, "duration": 4, "muted": True, "enabled": False, "volume": 0.35}
    )
    body["sequence"]["tracks"][0]["clips"].append(
        _clip(id="clip_2", shotId="sh_2", assetId="as_b", sourceIn=0, sourceOut=2,
              duration=2, timelineStart=6, muted=False, enabled=True, volume=1)
    )
    async with _client(store) as client:
        response = await client.put(f"/api/studio/projects/{PID}", json=body)
    assert response.status_code == 200, response.text
    saved = store.load(PID)
    assert saved["revision"] == current["revision"] + 1
    assert "baseRevision" not in saved
    clips = saved["sequence"]["tracks"][0]["clips"]
    assert [(clip["id"], clip["sourceIn"], clip["sourceOut"], clip["duration"], clip["muted"], clip["enabled"], clip["volume"]) for clip in clips] == [
        ("clip_1", 2, 6, 4, True, False, 0.35),
        ("clip_2", 0, 2, 2, False, True, 1),
    ]


async def test_conflicting_put_returns_current_revision_and_does_not_overwrite(tmp_path: Path):
    store = _store(tmp_path)
    original = store.load(PID)
    stale = copy.deepcopy(original)
    stale["title"] = "stale local edit"
    stale["sequence"]["tracks"][0]["clips"][0]["muted"] = True

    winner = copy.deepcopy(original)
    winner["title"] = "newer server edit"
    winner["revision"] = original["revision"] + 1
    store.save(winner)
    before_conflict = store.load(PID)

    async with _client(store) as client:
        response = await client.put(
            f"/api/studio/projects/{PID}",
            json=_put_body(stale, original["revision"]),
        )
    assert response.status_code == 409, response.text
    payload = response.json()
    assert payload["error"] == "REVISION_CONFLICT"
    assert payload["currentRevision"] == before_conflict["revision"]
    assert "project" not in payload  # 冲突响应只给当前 revision；比较内容走 GET。
    after = store.load(PID)
    assert after["title"] == "newer server edit"
    assert after["sequence"] == before_conflict["sequence"]
    assert after["revision"] == before_conflict["revision"]


@pytest.mark.parametrize("base_revision", [None, -1, True, "5", 1.5])
async def test_put_requires_explicit_valid_base_revision(tmp_path: Path, base_revision):
    store = _store(tmp_path)
    body = _put_body(store.load(PID))
    if base_revision is None:
        body.pop("baseRevision")
    else:
        body["baseRevision"] = base_revision
    async with _client(store) as client:
        response = await client.put(f"/api/studio/projects/{PID}", json=body)
    assert response.status_code == 400, response.text
    assert "baseRevision" in response.json()["error"]


async def test_invalid_edl_put_does_not_bump_revision_or_write(tmp_path: Path):
    store = _store(tmp_path)
    before = store.load(PID)
    body = _put_body(before, before["revision"])
    body["sequence"]["tracks"][0]["clips"][0]["assetId"] = "as_ghost"
    async with _client(store) as client:
        response = await client.put(f"/api/studio/projects/{PID}", json=body)
    assert response.status_code == 400, response.text
    assert any("EDL_ASSET_UNKNOWN" in error for error in response.json()["errors"])
    assert store.load(PID) == before


def test_create_and_spec_schema_share_v2_and_empty_sequence(tmp_path: Path):
    store = StudioStore(tmp_path)
    created = store.create("new")
    assert created["schemaVersion"] == studio_mod.SCHEMA_VERSION == 2
    assert created["sequence"]["tracks"][0]["clips"] == []
    validate_project(created)
