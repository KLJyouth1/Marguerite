"""选片（selectedClipAssetId）：校验 + 写入接口。

为什么单开一个文件：`tests/test_gateway/test_studio.py` 在协作 claims 里标注为只读
（另一条会话在改生成链路），所以这里只新增用例，不动那份文件。

契约（UI 与下游都依赖）：
1. 只有视频资产能当“成片”；图片只能当首帧，两者混在一起会让拼片静默拿到错东西。
2. 资产必须属于这个镜头（lineage.shotId 一致），否则等于把 B 镜的片子贴到 A 镜。
3. 写成功要落盘且 revision 自增；`clear` 必须真的删字段而不是写 null。
"""

from __future__ import annotations

from pathlib import Path

import httpx
import pytest
from starlette.applications import Starlette

from opensquilla.gateway import studio as studio_mod
from opensquilla.gateway.studio import StudioStore, StudioValidationError, validate_project


def _project(store: StudioStore) -> dict:
    project = store.create("选片用例")
    project["scenes"] = [{"id": "sc_1", "index": 1, "shotIds": ["sh_1", "sh_2"]}]
    project["shots"] = [
        {"id": "sh_1", "sceneId": "sc_1", "index": 1, "title": "本镜", "status": "generated", "stage": {}, "promptVersions": []},
        {"id": "sh_2", "sceneId": "sc_1", "index": 2, "title": "别的镜", "status": "generated", "stage": {}, "promptVersions": []},
    ]
    project["assets"] = [
        {"id": "as_clip_a", "kind": "video", "name": "a.mp4", "relPath": f"{project['id']}/assets/a.mp4", "lineage": {"shotId": "sh_1"}},
        {"id": "as_clip_b", "kind": "video", "name": "b.mp4", "relPath": f"{project['id']}/assets/b.mp4", "lineage": {"shotId": "sh_1"}},
        {"id": "as_foreign", "kind": "video", "name": "c.mp4", "relPath": f"{project['id']}/assets/c.mp4", "lineage": {"shotId": "sh_2"}},
        {"id": "as_still", "kind": "image", "name": "d.png", "relPath": f"{project['id']}/assets/d.png", "lineage": {"shotId": "sh_1"}},
    ]
    return store.save(project)


def _client(store: StudioStore):
    app = Starlette()
    studio_mod.register_studio_routes(app, store=store)
    return httpx.AsyncClient(transport=httpx.ASGITransport(app=app), base_url="http://t")


def test_validate_rejects_dangling_selected_clip(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["shots"][0]["selectedClipAssetId"] = "as_ghost"
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "selectedClipAssetId" in str(exc.value)


def test_validate_rejects_image_as_selected_clip(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["shots"][0]["selectedClipAssetId"] = "as_still"
    with pytest.raises(StudioValidationError) as exc:
        validate_project(project)
    assert "只接受视频资产" in str(exc.value)


def test_validate_accepts_video_selected_clip(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    project["shots"][0]["selectedClipAssetId"] = "as_clip_a"
    validate_project(project)  # 不抛即通过


async def test_select_clip_persists_and_bumps_revision(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    pid = project["id"]
    before = store.load(pid)["revision"]

    async with _client(store) as client:
        resp = await client.post(
            f"/api/studio/projects/{pid}/shots/sh_1/selected-clip",
            json={"assetId": "as_clip_b"},
        )
    assert resp.status_code == 200, resp.text
    assert resp.json() == {"ok": True, "shotId": "sh_1", "selectedClipAssetId": "as_clip_b"}

    saved = store.load(pid)
    assert saved["shots"][0]["selectedClipAssetId"] == "as_clip_b"
    assert saved["revision"] == before + 1
    # 另一镜不受影响
    assert "selectedClipAssetId" not in saved["shots"][1]


async def test_select_clip_clear_removes_field(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    pid = project["id"]
    async with _client(store) as client:
        await client.post(f"/api/studio/projects/{pid}/shots/sh_1/selected-clip", json={"assetId": "as_clip_a"})
        resp = await client.post(
            f"/api/studio/projects/{pid}/shots/sh_1/selected-clip",
            json={"clear": True},
        )
    assert resp.status_code == 200, resp.text
    assert resp.json()["selectedClipAssetId"] is None
    # 必须真的删键，而不是写 null（校验器对 None 与缺字段的语义不同）
    assert "selectedClipAssetId" not in store.load(pid)["shots"][0]


async def test_select_clip_rejects_foreign_image_and_unknown(tmp_path: Path):
    store = StudioStore(tmp_path)
    project = _project(store)
    pid = project["id"]
    async with _client(store) as client:
        foreign = await client.post(
            f"/api/studio/projects/{pid}/shots/sh_1/selected-clip",
            json={"assetId": "as_foreign"},
        )
        image = await client.post(
            f"/api/studio/projects/{pid}/shots/sh_1/selected-clip",
            json={"assetId": "as_still"},
        )
        ghost_asset = await client.post(
            f"/api/studio/projects/{pid}/shots/sh_1/selected-clip",
            json={"assetId": "as_ghost"},
        )
        ghost_shot = await client.post(
            f"/api/studio/projects/{pid}/shots/sh_nope/selected-clip",
            json={"assetId": "as_clip_a"},
        )
        empty = await client.post(
            f"/api/studio/projects/{pid}/shots/sh_1/selected-clip",
            json={},
        )
    assert foreign.status_code == 400 and "属于镜头 sh_2" in foreign.text
    assert image.status_code == 400 and "只有视频资产" in image.text
    assert ghost_asset.status_code == 404
    assert ghost_shot.status_code == 404
    assert empty.status_code == 400
    # 全失败的情况下不能留下半条写入
    assert "selectedClipAssetId" not in store.load(pid)["shots"][0]
