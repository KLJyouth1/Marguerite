"""制片台只读索引的离线用例（不联网、不依赖真实 ~/.marguerite）。

覆盖四类真实风险：
1. 目录不存在 → 返回空列表而不是抛异常（工作台首次启动就是这种状态）；
2. 坏 JSON → 进 errors，不影响其它工程（一个坏文件不该让整个列表挂掉）；
3. 计数正确（镜头/资产/任务按状态分桶），firstFrameAssetId 原样返回；
4. 越权 id（`../`）被拒——id 会拼进文件名，必须挡。
"""

from __future__ import annotations

import json
from pathlib import Path

import pytest
from fastapi.testclient import TestClient

from marguerite_workbench import studio_index
from marguerite_workbench.api import app


def _write_project(root: Path, project_id: str, **overrides) -> Path:
    projects = root / "projects"
    projects.mkdir(parents=True, exist_ok=True)
    data = {
        "schemaVersion": 1,
        "id": project_id,
        "title": "测试工程",
        "revision": 3,
        "createdAt": "2026-11-16T10:00:00+0800",
        "updatedAt": "2026-11-16T10:05:00+0800",
        "scenes": [{"id": "sc_1", "index": 1, "shotIds": ["sh_1", "sh_2"]}],
        "shots": [
            {
                "id": "sh_1",
                "sceneId": "sc_1",
                "index": 1,
                "title": "定妆",
                "status": "succeeded",
                "durationSec": 5,
                "firstFrameAssetId": "as_a",
            },
            {
                "id": "sh_2",
                "sceneId": "sc_1",
                "index": 2,
                "title": "凝望",
                "status": "failed",
                "durationSec": 5,
                "firstFrameAssetId": None,
            },
        ],
        "assets": [
            {"id": "as_a", "kind": "video", "relPath": f"{project_id}/assets/as_a.mp4", "lineage": {"shotId": "sh_1"}},
            {"id": "as_b", "kind": "video", "relPath": f"{project_id}/assets/as_b.mp4", "lineage": {"shotId": "sh_1"}},
            {"id": "as_c", "kind": "video", "relPath": f"{project_id}/assets/as_c.mp4", "lineage": {"shotId": "sh_2"}},
        ],
        "jobs": [
            {"id": "jb_1", "status": "succeeded", "progress": 100},
            {"id": "jb_2", "status": "failed", "errorCode": "PROVIDER_TASK_FAILED"},
        ],
    }
    data.update(overrides)
    path = projects / f"{project_id}.json"
    path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf-8")
    return root


def test_missing_directory_is_empty_not_error(tmp_path):
    result = studio_index.list_projects(tmp_path / "nope")
    assert result["projects"] == []
    assert result["errors"] == []
    assert result["root"].endswith("projects")


def test_summary_counts_and_selected_asset(tmp_path):
    _write_project(tmp_path, "st_aaaaaa11")
    result = studio_index.list_projects(tmp_path)
    assert result["errors"] == []
    (project,) = result["projects"]
    assert project["shotCount"] == 2
    assert project["sceneCount"] == 1
    assert project["assetCount"] == 3
    assert project["jobCounts"] == {"succeeded": 1, "failed": 1}
    assert project["lastJob"]["status"] == "failed"
    assert project["lastJob"]["errorCode"] == "PROVIDER_TASK_FAILED"

    by_shot = {shot["id"]: shot for shot in project["shots"]}
    assert by_shot["sh_1"]["assetCount"] == 2
    assert by_shot["sh_1"]["firstFrameAssetId"] == "as_a"
    # 没设就是 None —— 不能替用户补一个默认值
    assert by_shot["sh_2"]["firstFrameAssetId"] is None
    # 前端那个 selectedAssetId 不是镜头字段：即便工程里被人手写进去，也不得回读冒充
    assert "selectedAssetId" not in by_shot["sh_1"]


def test_broken_json_goes_to_errors(tmp_path):
    _write_project(tmp_path, "st_bbbbbb22")
    (tmp_path / "projects" / "st_cccccc33.json").write_text("{not json", encoding="utf-8")
    result = studio_index.list_projects(tmp_path)
    assert len(result["projects"]) == 1
    assert len(result["errors"]) == 1
    assert result["errors"][0]["file"] == "st_cccccc33.json"


def test_sorted_by_updated_at_desc(tmp_path):
    _write_project(tmp_path, "st_aaaaaa11", updatedAt="2026-11-15T10:00:00+0800")
    _write_project(tmp_path, "st_bbbbbb22", updatedAt="2026-11-16T10:00:00+0800")
    result = studio_index.list_projects(tmp_path)
    assert [p["id"] for p in result["projects"]] == ["st_bbbbbb22", "st_aaaaaa11"]


def test_get_project_rejects_traversal(tmp_path):
    _write_project(tmp_path, "st_aaaaaa11")
    assert studio_index.get_project("../st_aaaaaa11", tmp_path) is None
    assert studio_index.get_project("st_aaaaaa11/../../x", tmp_path) is None
    assert studio_index.get_project("st_ffffffff", tmp_path) is None


def test_get_project_includes_assets(tmp_path):
    _write_project(tmp_path, "st_aaaaaa11")
    project = studio_index.get_project("st_aaaaaa11", tmp_path)
    assert project is not None
    assert [a["id"] for a in project["assets"]] == ["as_a", "as_b", "as_c"]
    assert project["assets"][0]["shotId"] == "sh_1"


def test_http_endpoints(tmp_path, monkeypatch):
    # MARGUERITE_HOME 指的是"家目录"，studio_index 会再拼一层 `studio/projects`。
    _write_project(tmp_path / "studio", "st_aaaaaa11")
    monkeypatch.setenv("MARGUERITE_HOME", str(tmp_path))

    with TestClient(app) as client:
        listing = client.get("/api/studio/projects")
        assert listing.status_code == 200
        payload = listing.json()
        assert [p["id"] for p in payload["projects"]] == ["st_aaaaaa11"]

        detail = client.get("/api/studio/projects/st_aaaaaa11")
        assert detail.status_code == 200
        assert detail.json()["shots"][0]["id"] == "sh_1"

        missing = client.get("/api/studio/projects/st_deadbeef")
        assert missing.status_code == 404

        traversal = client.get("/api/studio/projects/..%2Fst_aaaaaa11")
        assert traversal.status_code == 404


# ---------------------------------------------------------------------------
# 资产库：尺寸与存在性必须是量出来的
def test_list_assets_reports_real_size_and_missing(tmp_path):
    _write_project(tmp_path, "st_aaaaaa11")
    base = tmp_path / "projects" / "st_aaaaaa11"
    (base / "assets").mkdir(parents=True, exist_ok=True)
    (base / "assets" / "as_a.mp4").write_bytes(b"0123456789")  # 10 B
    # as_b.mp4 / as_c.mp4 故意不落盘：模拟工程引用了已被手工删掉的资产

    result = studio_index.list_assets(tmp_path)
    assert result["errors"] == []
    by_id = {a["id"]: a for a in result["assets"]}
    assert by_id["as_a"]["sizeBytes"] == 10
    assert by_id["as_a"]["exists"] is True
    assert by_id["as_b"]["exists"] is False
    assert by_id["as_b"]["sizeBytes"] == 0
    # 镜头标题要能对上，不是只给一个 id
    assert by_id["as_a"]["shotTitle"] == "定妆"
    assert by_id["as_a"]["projectTitle"] == "测试工程"


def test_list_assets_rejects_escaping_relpath(tmp_path):
    _write_project(
        tmp_path,
        "st_aaaaaa11",
        assets=[{"id": "as_evil", "kind": "video", "relPath": "../../etc/passwd", "lineage": {}}],
    )
    result = studio_index.list_assets(tmp_path)
    (asset,) = result["assets"]
    assert asset["relPath"] == ""
    assert asset["exists"] is False
    assert asset["sizeBytes"] == 0


def test_assets_endpoint(tmp_path, monkeypatch):
    _write_project(tmp_path / "studio", "st_aaaaaa11")
    base = tmp_path / "studio" / "projects" / "st_aaaaaa11" / "assets"
    base.mkdir(parents=True, exist_ok=True)
    (base / "as_a.mp4").write_bytes(b"0123456789")
    monkeypatch.setenv("MARGUERITE_HOME", str(tmp_path))

    with TestClient(app) as client:
        response = client.get("/api/studio/assets")
        assert response.status_code == 200
        payload = response.json()
        assert len(payload["assets"]) == 3
        sized = [a for a in payload["assets"] if a["exists"]]
        assert len(sized) == 1
        assert sized[0]["sizeBytes"] == 10


# ---------------------------------------------------------------------------
# 场务巡检：每一项都是真数据比对，不是一个笼统的“健康分”
def _audit_codes(tmp_path) -> list[tuple[str, str]]:
    result = studio_index.audit_projects(tmp_path)
    return [(f["code"], f["severity"]) for f in result["findings"]]


def test_audit_flags_missing_files_and_two_failed_jobs(tmp_path):
    _write_project(tmp_path, "st_aaaaaa11")
    base = tmp_path / "projects" / "st_aaaaaa11" / "assets"
    base.mkdir(parents=True, exist_ok=True)
    (base / "as_a.mp4").write_bytes(b"0123456789")

    result = studio_index.audit_projects(tmp_path)
    codes = [(f["code"], f["projectId"]) for f in result["findings"]]
    missing = [c for c in codes if c[0] == "asset_missing"]
    assert len(missing) == 2, codes  # as_b / as_c 未落盘，as_a 在盘
    assert all(c[1] == "st_aaaaaa11" for c in missing)
    assert ("job_failed", "st_aaaaaa11") in codes  # jb_2 status=failed
    assert result["bySeverity"]["error"] >= 2
    assert result["projects"] == 1


def test_audit_flags_size_mismatch_against_disk(tmp_path):
    _write_project(
        tmp_path,
        "st_aaaaaa11",
        assets=[
            {
                "id": "as_a",
                "kind": "video",
                "relPath": "st_aaaaaa11/assets/as_a.mp4",
                "bytes": 999,
                "lineage": {"shotId": "sh_1"},
            }
        ],
    )
    base = tmp_path / "projects" / "st_aaaaaa11" / "assets"
    base.mkdir(parents=True, exist_ok=True)
    (base / "as_a.mp4").write_bytes(b"0123456789")  # 实际 10 B

    finding = [f for f in studio_index.audit_projects(tmp_path)["findings"] if f["code"] == "asset_size_mismatch"]
    assert len(finding) == 1
    assert finding[0]["declaredBytes"] == 999
    assert finding[0]["actualBytes"] == 10


def test_audit_flags_firstframe_pointing_at_unknown_or_foreign_asset(tmp_path):
    _write_project(
        tmp_path,
        "st_aaaaaa11",
        assets=[
            {"id": "as_a", "kind": "video", "relPath": "st_aaaaaa11/assets/as_a.mp4", "lineage": {"shotId": "sh_2"}},
            {"id": "as_img", "kind": "image", "relPath": "st_aaaaaa11/assets/as_img.png", "lineage": {"shotId": "sh_3"}},
        ],
        shots=[
            {"id": "sh_1", "index": 1, "title": "首帧是别的镜的资产", "status": "succeeded", "firstFrameAssetId": "as_a"},
            {"id": "sh_2", "index": 2, "title": "首帧不存在", "status": "succeeded", "firstFrameAssetId": "as_ghost"},
            {"id": "sh_3", "index": 3, "title": "有图片未设首帧", "status": "generated"},
            {"id": "sh_4", "index": 4, "title": "纯视频不需要首帧", "status": "succeeded"},
        ],
    )
    findings = studio_index.audit_projects(tmp_path)["findings"]
    by_code = {}
    for f in findings:
        by_code.setdefault(f["code"], []).append(f)
    assert by_code["shot_firstframe_foreign"][0]["shotTitle"] == "首帧是别的镜的资产"
    assert by_code["shot_firstframe_missing"][0]["firstFrameAssetId"] == "as_ghost"
    # 有图片候选且未设首帧 → 可行动的信息（不是错误）
    assert by_code["shot_images_without_firstframe"][0]["shotTitle"] == "有图片未设首帧"
    assert by_code["shot_images_without_firstframe"][0]["severity"] == "info"
    # 纯视频镜头不报：文本生视频本来就没有首帧
    titles = [f["shotTitle"] for f in findings if f["code"] == "shot_images_without_firstframe"]
    assert "纯视频不需要首帧" not in titles
    # 旧的假字段巡检必须消失：schema 里没有 selectedAssetId
    assert "shot_generated_unselected" not in by_code


def test_audit_flags_clip_problems(tmp_path):
    _write_project(
        tmp_path,
        "st_aaaaaa11",
        assets=[
            {"id": "as_v1", "kind": "video", "relPath": "st_aaaaaa11/assets/v1.mp4", "lineage": {"shotId": "sh_1"}},
            {"id": "as_v3", "kind": "video", "relPath": "st_aaaaaa11/assets/v3.mp4", "lineage": {"shotId": "sh_3"}},
            {"id": "as_img", "kind": "image", "relPath": "st_aaaaaa11/assets/x.png", "lineage": {"shotId": "sh_3"}},
            {"id": "as_v4", "kind": "video", "relPath": "st_aaaaaa11/assets/v4.mp4", "lineage": {"shotId": "sh_4"}},
            {"id": "as_v5", "kind": "video", "relPath": "st_aaaaaa11/assets/v5.mp4", "lineage": {"shotId": "sh_4"}},
        ],
        shots=[
            {"id": "sh_1", "index": 1, "title": "选片悬空", "status": "generated", "selectedClipAssetId": "as_ghost"},
            {"id": "sh_2", "index": 2, "title": "选片跨镜", "status": "generated", "selectedClipAssetId": "as_v3"},
            {"id": "sh_3", "index": 3, "title": "选片不是视频", "status": "generated", "selectedClipAssetId": "as_img"},
            {"id": "sh_4", "index": 4, "title": "多候选未选", "status": "generated"},
        ],
    )
    findings = studio_index.audit_projects(tmp_path)["findings"]
    by_code = {}
    for f in findings:
        by_code.setdefault(f["code"], []).append(f)
    assert by_code["shot_clip_missing"][0]["selectedClipAssetId"] == "as_ghost"
    assert by_code["shot_clip_missing"][0]["severity"] == "error"
    assert by_code["shot_clip_foreign"][0]["shotTitle"] == "选片跨镜"
    assert by_code["shot_clip_not_video"][0]["shotTitle"] == "选片不是视频"
    assert by_code["shot_clip_not_video"][0]["severity"] == "error"
    assert [f["shotTitle"] for f in by_code["shot_clips_unselected"]] == ["多候选未选"]
    # 已选了片（哪怕选错）就不该再报「未选」
    assert all(f["shotTitle"] != "选片跨镜" for f in by_code["shot_clips_unselected"])


def test_audit_silent_when_single_candidate_unselected(tmp_path):
    """只有一条视频候选时「未选」不是问题 —— 否则全库会冒出一堆无意义的待办。"""
    _write_project(
        tmp_path,
        "st_aaaaaa11",
        assets=[
            {"id": "as_v1", "kind": "video", "relPath": "st_aaaaaa11/assets/v1.mp4", "lineage": {"shotId": "sh_1"}}
        ],
        shots=[{"id": "sh_1", "index": 1, "title": "唯一候选", "status": "generated"}],
    )
    codes = {code for code, _sev in _audit_codes(tmp_path)}
    assert "shot_clips_unselected" not in codes


def test_audit_flags_escaping_relpath_and_bad_json(tmp_path):
    _write_project(
        tmp_path,
        "st_aaaaaa11",
        assets=[{"id": "as_evil", "kind": "video", "relPath": "../outside.mp4", "lineage": {}}],
    )
    (tmp_path / "projects" / "st_broken.json").write_text("{not json", encoding="utf-8")

    codes = _audit_codes(tmp_path)
    assert ("asset_path_escape", "error") in codes
    assert ("project_bad_json", "error") in codes


def test_audit_reports_empty_project_and_endpoint(tmp_path, monkeypatch):
    _write_project(tmp_path / "studio", "st_aaaaaa11", shots=[], assets=[], jobs=[])
    monkeypatch.setenv("MARGUERITE_HOME", str(tmp_path))

    with TestClient(app) as client:
        response = client.get("/api/studio/audit")
        assert response.status_code == 200
        payload = response.json()
        assert payload["projects"] == 1
        assert set(payload["bySeverity"]) == {"error", "warn", "info"}
        assert any(f["code"] == "project_no_shots" for f in payload["findings"])
        assert any(f["code"] == "project_no_assets" for f in payload["findings"])
