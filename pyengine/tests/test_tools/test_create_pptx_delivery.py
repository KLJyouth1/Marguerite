"""create_pptx must be reachable by default and must produce a real, openable deck."""

from __future__ import annotations

import json
from pathlib import Path

import pytest

import opensquilla.tools.builtin  # noqa: F401
from opensquilla.tool_boundary import ToolCall
from opensquilla.tools.dispatch import build_tool_handler
from opensquilla.tools.registry import get_default_registry
from opensquilla.tools.types import CallerKind, ToolContext, current_tool_context


def _owner_ctx(tmp_path: Path) -> ToolContext:
    return ToolContext(
        is_owner=True,
        caller_kind=CallerKind.AGENT,
        session_key="webchat:pptx-delivery",
        agent_id="main",
        workspace_dir=str(tmp_path),
        artifact_media_root=str(tmp_path / "artifacts"),
        artifact_session_id="session-pptx-1",
        run_mode="full",
    )


def test_create_pptx_is_visible_in_the_owner_default_surface() -> None:
    registry = get_default_registry()
    names = {
        tool.name
        for tool in registry.to_tool_definitions(
            ToolContext(is_owner=True, caller_kind=CallerKind.AGENT)
        )
    }
    assert "create_pptx" in names


@pytest.mark.asyncio
async def test_create_pptx_publishes_an_openable_deck_with_shapes(tmp_path: Path) -> None:
    from pptx import Presentation

    ctx = _owner_ctx(tmp_path)
    handler = build_tool_handler(get_default_registry(), ctx)
    token = current_tool_context.set(ctx)
    try:
        result = await handler(
            ToolCall(
                tool_use_id="pptx-1",
                tool_name="create_pptx",
                arguments={
                    "name": "delivery-check.pptx",
                    "slides": [
                        {
                            "title": "交付验证",
                            "bullets": ["原生 pptx", "可打开", "shapes 非零"],
                        },
                        {"title": "第二页", "body": "正文内容\n第二行"},
                    ],
                },
            )
        )
    finally:
        current_tool_context.reset(token)

    assert result.is_error is False, result.content
    payload = json.loads(result.content)
    assert payload["status"] in {"published", "already_published"}

    artifact = payload["artifact"]
    assert artifact["name"].endswith(".pptx")
    # The store keeps the bytes as ``data`` next to a ``meta.json``; locate the
    # artifact directory rather than guessing a .pptx filename on disk.
    metas = list((tmp_path / "artifacts").rglob("meta.json"))
    assert metas, f"no artifact metadata under {tmp_path / 'artifacts'}"
    meta = json.loads(metas[0].read_text(encoding="utf-8"))
    assert meta["id"] == artifact["id"]
    material = metas[0].parent / "data"
    assert material.is_file() and material.stat().st_size > 0

    deck = Presentation(str(material))
    assert len(deck.slides) == 2
    total_shapes = sum(len(slide.shapes) for slide in deck.slides)
    assert total_shapes >= 4
    assert deck.slides[0].shapes.title.text == "交付验证"
