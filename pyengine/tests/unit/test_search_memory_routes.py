"""HTTP 面冒烟：`/api/search/*` 与 `/api/memory/*` 在最小 Starlette 应用上的真实响应。"""

from __future__ import annotations

from pathlib import Path

from starlette.applications import Starlette
from starlette.testclient import TestClient

from opensquilla.gateway.content_index import ContentIndex, SourceDoc
from opensquilla.gateway.memory_routes import register_memory_routes
from opensquilla.gateway.search_routes import register_search_routes
from opensquilla.memory.agent_memory import AgentMemory


def _app(tmp_path: Path) -> tuple[TestClient, ContentIndex, AgentMemory]:
    index = ContentIndex(tmp_path / "index")
    index.build(
        docs=[
            SourceDoc(
                id="skill:demo",
                type="skill",
                project="",
                title="检索演示",
                body="把提示词案例和媒体资产放进统一索引",
                path="/tmp/demo.yaml",
                mtime=1_700_000_000.0,
                size=10,
                sha256="x",
                meta={"surface": "/skills", "relPath": "demo.yaml"},
                tags=["索引"],
            )
        ]
    )
    memory = AgentMemory(tmp_path / "memory.db")
    app = Starlette()
    register_search_routes(app, index=index)
    register_memory_routes(app, memory=memory)
    return TestClient(app), index, memory


def test_search_routes(tmp_path: Path) -> None:
    client, index, memory = _app(tmp_path)
    response = client.get("/api/search", params={"q": "统一索引", "types": "skill"})
    assert response.status_code == 200
    payload = response.json()
    assert payload["ok"] is True
    assert payload["items"][0]["id"] == "skill:demo"
    assert payload["items"][0]["matchedFields"]

    stats = client.get("/api/search/stats").json()
    assert stats["docs"] == 1
    assert stats["indexBytes"] > 0

    # 注：`POST /api/search/reindex` 会按真实来源重建索引，单测里不跑；
    # 增量计数由 test_content_index.py 直接覆盖。
    index.close()
    memory.close()


def test_memory_routes_enforce_source_and_versioning(tmp_path: Path) -> None:
    client, index, memory = _app(tmp_path)
    rejected = client.post(
        "/api/memory/items",
        json={
            "kind": "fact",
            "title": "无来源",
            "body": "x",
            "source": {"kind": "file", "ref": ""},
        },
    )
    assert rejected.status_code == 400
    assert rejected.json()["ok"] is False

    created = client.post(
        "/api/memory/items",
        json={
            "kind": "decision",
            "title": "新面放侧车",
            "body": "Rust 网关对未知 /api 转发侧车",
            "source": {"kind": "file", "ref": "core/src/gateway/sidecar_proxy.rs"},
            "actor": "agent",
        },
    )
    assert created.status_code == 201
    item_id = created.json()["id"]
    assert created.json()["item"]["id"] == item_id
    assert created.json()["item"]["version"] == 1

    detail = client.get(f"/api/memory/items/{item_id}").json()
    assert detail["item"]["provenance"]["sourceRef"].endswith("sidecar_proxy.rs")
    assert detail["item"]["history"] == []

    no_reason = client.put(f"/api/memory/items/{item_id}", json={"body": "改", "actor": "user"})
    assert no_reason.status_code == 400

    updated = client.put(
        f"/api/memory/items/{item_id}",
        json={"body": "改：增量构建", "actor": "user", "reason": "用户要求增量"},
    )
    assert updated.status_code == 200
    assert updated.json()["version"] == 2
    assert updated.json()["item"]["version"] == 2
    assert updated.json()["item"]["provenance"]["updatedBy"] == "user"

    client.put(
        "/api/memory/tasks/t1",
        json={
            "project": "demo",
            "phase": "实施",
            "summary": "接侧车",
            "files": [],
            "decisions": ["复用 ArtifactStore"],
        },
    )
    context = client.get("/api/memory/context", params={"taskId": "t1", "budgetChars": 2000}).json()
    assert context["ok"] is True
    assert "复用 ArtifactStore" in context["text"]
    again = client.get("/api/memory/context", params={"taskId": "t1", "budgetChars": 2000}).json()
    assert again["cacheHit"] is True

    stats = client.get("/api/memory/stats").json()
    assert stats["cache"]["lookups"] == 2
    assert stats["cache"]["hits"] == 1

    expired = client.post("/api/memory/sweep").json()
    assert expired["ok"] is True
    index.close()
    memory.close()


def _oversized_chunks(total: int, size: int = 4096):
    """chunked 传输：没有 Content-Length，只能靠流式读入时计长度。"""
    remaining = total
    while remaining > 0:
        n = min(size, remaining)
        yield b"x" * n
        remaining -= n


def test_memory_and_search_reject_oversized_body(tmp_path: Path, monkeypatch) -> None:
    """请求体超限必须在读进内存前就拒（413），不能先把整个 body 攒下来。"""
    from opensquilla.gateway import memory_routes, search_routes

    client, index, memory = _app(tmp_path)
    monkeypatch.setattr(memory_routes, "MAX_BODY_BYTES", 1024)
    monkeypatch.setattr(search_routes, "MAX_BODY_BYTES", 1024)

    declared = client.post(
        "/api/memory/items",
        content=b"x" * 4096,
        headers={"content-type": "application/json"},
    )
    assert declared.status_code == 413
    assert declared.json()["ok"] is False

    chunked = client.post(
        "/api/memory/items",
        content=_oversized_chunks(4096),
        headers={"content-type": "application/json"},
    )
    assert chunked.status_code == 413

    reindex = client.post(
        "/api/search/reindex",
        content=_oversized_chunks(4096),
        headers={"content-type": "application/json"},
    )
    assert reindex.status_code == 413
    assert reindex.json()["ok"] is False

    index.close()
    memory.close()
