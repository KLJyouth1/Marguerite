"""真实会话 memory_save → AgentMemory 账本镜像（直接覆盖镜像 helper）。"""

from __future__ import annotations

from types import SimpleNamespace

from opensquilla.memory.agent_memory import AgentMemory
from opensquilla.tools.builtin.memory_tools import _mirror_memory_save_to_ledger
from opensquilla.tools.types import CallerKind, ToolContext, current_tool_context


def _ctx(**kwargs) -> ToolContext:
    base = {"is_owner": True, "caller_kind": CallerKind.AGENT, "agent_id": "main"}
    base.update(kwargs)
    return ToolContext(**base)


def test_session_save_is_mirrored_with_provenance(tmp_path, monkeypatch) -> None:
    monkeypatch.setenv("MARGUERITE_AGENT_MEMORY_DB", str(tmp_path / "ledger.db"))
    workspace = tmp_path / "ws"
    (workspace / "memory").mkdir(parents=True)
    note = workspace / "memory" / "2026-11-16.md"
    note.write_text("alpha ledger mirror body\n", encoding="utf-8")

    token = current_tool_context.set(_ctx(session_key="sess-mirror-1"))
    try:
        _mirror_memory_save_to_ledger(
            SimpleNamespace(workspace_dir=str(workspace)),
            path="memory/2026-11-16.md",
            content="alpha ledger mirror body",
        )
    finally:
        current_tool_context.reset(token)

    mem = AgentMemory()
    hits = mem.search("alpha")["items"]
    assert len(hits) == 1
    item = mem.get(hits[0]["id"])
    assert item["title"] == "memory:memory/2026-11-16.md"
    assert item["version"] == 1
    assert item["body"].strip() == "alpha ledger mirror body"
    assert item["provenance"]["sourceRef"] == "memory:memory/2026-11-16.md"
    assert item["provenance"]["session"] == "sess-mirror-1"
    assert item["scope"] == "global"
    assert item["project"] == ""


def test_session_workspace_save_is_project_scoped(tmp_path, monkeypatch) -> None:
    monkeypatch.setenv("MARGUERITE_AGENT_MEMORY_DB", str(tmp_path / "ledger.db"))
    workspace = tmp_path / "ws"
    (workspace / "memory").mkdir(parents=True)
    note = workspace / "memory" / "2026-11-16.md"
    note.write_text("alpha project mirror body\n", encoding="utf-8")

    token = current_tool_context.set(
        _ctx(session_key="sess-mirror-project", workspace_id="ws-project-1")
    )
    try:
        _mirror_memory_save_to_ledger(
            SimpleNamespace(workspace_dir=str(workspace)),
            path="memory/2026-11-16.md",
            content="alpha project mirror body",
        )
    finally:
        current_tool_context.reset(token)

    mem = AgentMemory()
    hits = mem.search("alpha")["items"]
    assert len(hits) == 1
    item = mem.get(hits[0]["id"])
    assert item["scope"] == "project"
    assert item["project"] == "ws-project-1"
    assert item["provenance"]["session"] == "sess-mirror-project"


def test_repeat_save_revisions_same_item(tmp_path, monkeypatch) -> None:
    monkeypatch.setenv("MARGUERITE_AGENT_MEMORY_DB", str(tmp_path / "ledger.db"))
    workspace = tmp_path / "ws"
    (workspace / "memory").mkdir(parents=True)
    note = workspace / "memory" / "2026-11-16.md"
    note.write_text("alpha\n", encoding="utf-8")

    token = current_tool_context.set(_ctx(session_key="sess-mirror-2"))
    try:
        _mirror_memory_save_to_ledger(
            SimpleNamespace(workspace_dir=str(workspace)),
            path="memory/2026-11-16.md",
            content="alpha",
        )
        note.write_text("alpha\nbeta\n", encoding="utf-8")
        _mirror_memory_save_to_ledger(
            SimpleNamespace(workspace_dir=str(workspace)),
            path="memory/2026-11-16.md",
            content="beta",
        )
    finally:
        current_tool_context.reset(token)

    hits = AgentMemory().search("beta")["items"]
    assert len(hits) == 1
    item = AgentMemory().get(hits[0]["id"])
    assert item["version"] == 2
    assert "alpha" in item["body"] and "beta" in item["body"]
    assert [rev["version"] for rev in item["history"]] == [1]


def test_save_without_session_is_not_mirrored(tmp_path, monkeypatch) -> None:
    monkeypatch.setenv("MARGUERITE_AGENT_MEMORY_DB", str(tmp_path / "ledger.db"))
    workspace = tmp_path / "ws"
    workspace.mkdir()

    # 无 ToolContext：离线调用/单测不得写账本
    _mirror_memory_save_to_ledger(
        SimpleNamespace(workspace_dir=str(workspace)),
        path="memory/offline.md",
        content="offline only",
    )
    assert AgentMemory().search("offline")["total"] == 0


def test_flush_without_session_key_uses_channel_identity(tmp_path, monkeypatch) -> None:
    monkeypatch.setenv("MARGUERITE_AGENT_MEMORY_DB", str(tmp_path / "ledger.db"))
    workspace = tmp_path / "ws"
    workspace.mkdir()

    token = current_tool_context.set(
        _ctx(source_kind="flush", channel_id="flush:main", source_name="reset")
    )
    try:
        _mirror_memory_save_to_ledger(
            SimpleNamespace(workspace_dir=str(workspace)),
            path="memory/flush.md",
            content="flush candidate",
        )
    finally:
        current_tool_context.reset(token)

    hits = AgentMemory().search("flush")["items"]
    assert len(hits) == 1
    item = AgentMemory().get(hits[0]["id"])
    assert item["provenance"]["session"] == "flush:main"

