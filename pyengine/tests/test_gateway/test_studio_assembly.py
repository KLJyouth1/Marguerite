from __future__ import annotations

# WALLCLOCK-OK: durationSec 是媒体元数据，不是耗时测量；断言校验拼接结果，不使用墙钟。

import json
import shutil
import subprocess
from pathlib import Path

import pytest
from starlette.applications import Starlette
from starlette.testclient import TestClient

from opensquilla.gateway.studio import StudioStore, register_studio_routes


def _clip(path: Path, color: str, seconds: float = 0.6) -> None:
    subprocess.run(
        [
            shutil.which("ffmpeg") or "ffmpeg",
            "-y",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            f"color=c={color}:s=160x90:r=24:d={seconds}",
            "-pix_fmt",
            "yuv420p",
            "-c:v",
            "libx264",
            str(path),
        ],
        check=True,
        capture_output=True,
    )


@pytest.mark.skipif(shutil.which("ffmpeg") is None, reason="ffmpeg unavailable")
def test_assemble_concatenates_selected_clips_and_registers_asset(tmp_path: Path) -> None:
    store = StudioStore(root=tmp_path)
    project_id = "st_aaaaaa11"
    assets_dir = store.projects / project_id / "assets"
    assets_dir.mkdir(parents=True)
    _clip(assets_dir / "as_a.mp4", "red")
    _clip(assets_dir / "as_b.mp4", "blue")
    project = {
        "id": project_id,
        "title": "Assembly test",
        "revision": 1,
        "brief": {"logline": "", "genre": "", "style": "", "aspectRatio": "16:9", "language": "en"},
        "scenes": [],
        "shots": [
            {"id": "sh_a", "index": 1, "title": "A", "durationSec": 0.6},
            {"id": "sh_b", "index": 2, "title": "B", "durationSec": 0.6},
        ],
        "assets": [
            {
                "id": "as_a",
                "kind": "video",
                "name": "a.mp4",
                "relPath": f"{project_id}/assets/as_a.mp4",
                "lineage": {"shotId": "sh_a"},
            },
            {
                "id": "as_b",
                "kind": "video",
                "name": "b.mp4",
                "relPath": f"{project_id}/assets/as_b.mp4",
                "lineage": {"shotId": "sh_b"},
            },
        ],
    }
    store.save(project)

    app = Starlette()
    register_studio_routes(app, store=store)
    client = TestClient(app)
    response = client.post(
        f"/api/studio/projects/{project_id}/assemble",
        json={
            "items": [
                {"shotId": "sh_b", "assetId": "as_b"},
                {"shotId": "sh_a", "assetId": "as_a"},
            ]
        },
    )
    assert response.status_code == 201, response.text
    payload = response.json()
    assert payload["ok"] is True
    assert payload["shotIds"] == ["sh_b", "sh_a"]
    assert payload["sourceAssetIds"] == ["as_b", "as_a"]
    assert payload["durationSec"] == pytest.approx(1.2, abs=0.15)

    saved = json.loads(store.project_path(project_id).read_text(encoding="utf-8"))
    created = next(asset for asset in saved["assets"] if asset["id"] == payload["asset"]["id"])
    assert created["origin"] == "assembly"
    assert created["lineage"]["shotIds"] == ["sh_b", "sh_a"]
    assert Path(store.projects / created["relPath"]).is_file()
    assert created["durationSec"] == pytest.approx(1.2, abs=0.15)


def test_assemble_rejects_asset_from_another_shot(tmp_path: Path) -> None:
    store = StudioStore(root=tmp_path)
    project_id = "st_bbbbbb22"
    (store.projects / project_id / "assets").mkdir(parents=True)
    project = {
        "id": project_id,
        "title": "Bad assembly",
        "revision": 1,
        "brief": {"logline": "", "genre": "", "style": "", "aspectRatio": "16:9", "language": "en"},
        "scenes": [],
        "shots": [{"id": "sh_a", "index": 1, "title": "A", "durationSec": 1}],
        "assets": [
            {
                "id": "as_b",
                "kind": "video",
                "name": "b.mp4",
                "relPath": f"{project_id}/assets/as_b.mp4",
                "lineage": {"shotId": "sh_b"},
            }
        ],
    }
    store.save(project)
    app = Starlette()
    register_studio_routes(app, store=store)
    response = TestClient(app).post(
        f"/api/studio/projects/{project_id}/assemble",
        json={"items": [{"shotId": "sh_a", "assetId": "as_b"}]},
    )
    assert response.status_code == 400
    assert "不能拼进" in response.json()["error"]
