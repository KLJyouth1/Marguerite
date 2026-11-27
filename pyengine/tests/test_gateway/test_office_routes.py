"""``/api/office/*`` 路由用例：模板目录、结构预览、真生成、失败码、打开目录边界。

重点断言「失败不静默」：缺图片给 ``IMAGE_NOT_FOUND`` 而不是 200，
``reveal`` 不接受未生成过的路径（否则就成了任意路径执行入口）。
"""

from __future__ import annotations

from pathlib import Path

import pytest
from starlette.applications import Starlette
from starlette.testclient import TestClient

from opensquilla.gateway.office_routes import register_office_routes
from opensquilla.office.templates import TEMPLATES


@pytest.fixture()
def client() -> TestClient:
    app = Starlette()
    register_office_routes(app, config=None, session_manager=None)
    return TestClient(app)


def _docx_spec(tmp_path: Path, **overrides):
    spec = dict(TEMPLATES["formal-report"]["content"]["docx"])
    spec.update(format="docx", template="formal-report", outputDir=str(tmp_path), filename="r.docx")
    spec.update(overrides)
    return spec


def test_templates_endpoint_lists_three_styles_with_probes(client: TestClient):
    response = client.get("/api/office/templates")
    assert response.status_code == 200
    body = response.json()
    assert [item["id"] for item in body["templates"]] == [
        "formal-report",
        "product-launch",
        "data-report",
    ]
    assert body["dependencies"]["python-pptx"]["available"] is True
    assert body["fonts"]["cjkReady"] is True
    assert body["fonts"]["searched"]


def test_preview_returns_outline_without_writing(client: TestClient, tmp_path: Path):
    response = client.post("/api/office/preview", json=_docx_spec(tmp_path))
    assert response.status_code == 200
    body = response.json()
    assert body["outline"]["kind"] == "blocks"
    headings = [item["text"] for item in body["outline"]["headings"]]
    assert "一、季度总览" in headings
    assert not (tmp_path / "r.docx").exists()


def test_generate_writes_file_and_reports_readout(client: TestClient, tmp_path: Path):
    response = client.post("/api/office/generate", json=_docx_spec(tmp_path))
    assert response.status_code == 200
    body = response.json()
    assert body["ok"] is True
    path = Path(body["path"])
    assert path.is_file()
    assert body["bytes"] == path.stat().st_size
    assert body["metrics"]["tables"] >= 3
    assert body["folder"] == str(tmp_path)


def test_generate_reports_missing_image_code(client: TestClient, tmp_path: Path):
    spec = _docx_spec(
        tmp_path,
        filename="bad.docx",
        blocks=[{"type": "image", "path": str(tmp_path / "nope.png")}],
    )
    response = client.post("/api/office/generate", json=spec)
    assert response.status_code == 400
    body = response.json()
    assert body["ok"] is False
    assert body["code"] == "IMAGE_NOT_FOUND"
    assert body["remedy"]


def test_generate_rejects_empty_content(client: TestClient, tmp_path: Path):
    response = client.post(
        "/api/office/generate",
        json={"format": "xlsx", "outputDir": str(tmp_path), "sheets": []},
    )
    assert response.status_code == 400
    assert response.json()["code"] == "EMPTY_CONTENT"


def test_reveal_refuses_unknown_path(client: TestClient, tmp_path: Path):
    stranger = tmp_path / "stranger.docx"
    stranger.write_bytes(b"x")
    response = client.post("/api/office/reveal", json={"path": str(stranger)})
    assert response.status_code == 403
    assert response.json()["code"] == "PATH_NOT_GENERATED"


def test_reveal_accepts_generated_path(client: TestClient, tmp_path: Path, monkeypatch):
    from opensquilla.gateway import office_routes

    spawned: list[list[str]] = []
    monkeypatch.setattr(office_routes, "_spawn", lambda argv: spawned.append(argv))

    generated = client.post("/api/office/generate", json=_docx_spec(tmp_path)).json()
    response = client.post("/api/office/reveal", json={"path": generated["path"], "action": "reveal"})
    assert response.status_code == 200
    body = response.json()
    assert body["ok"] is True
    assert body["folder"] == generated["folder"]
    assert spawned and "explorer.exe" in spawned[0][0]


def test_bad_json_body_is_reported(client: TestClient):
    response = client.post(
        "/api/office/preview",
        content=b"not json",
        headers={"content-type": "application/json"},
    )
    assert response.status_code == 400
    assert response.json()["code"] == "INVALID_SPEC"
