"""Memory lifecycle contracts: recall horizon, prune opt-in, and save dedupe."""

from __future__ import annotations

import json
import os
import time
from pathlib import Path

import structlog.testing

from opensquilla.memory.store import LongTermMemoryStore
from opensquilla.memory.sync_manager import MemorySyncManager
from opensquilla.memory.types import MemorySource
from opensquilla.tools.builtin.memory_tools import create_memory_tools
from opensquilla.tools.registry import ToolRegistry

_TTL_DAYS = 180
_BODY = (
    "The release train deploys every second Tuesday from the production branch "
    "and requires a signed change ticket before rollout."
)


def _save_handler(workspace: Path, store: LongTermMemoryStore):
    registry = ToolRegistry()
    create_memory_tools(
        stores=store,
        retrievers=object(),  # type: ignore[arg-type]
        memory_dir=str(workspace),
        registry=registry,
        memory_source="workspace",
    )
    registered = registry.get("memory_save")
    assert registered is not None
    return registered.handler


def _memory_files(workspace: Path) -> list[Path]:
    return sorted((workspace / "memory").rglob("*.md"))


async def _store_with_note(
    tmp_path: Path,
    *,
    mtime: float,
    remember_ttl: bool,
) -> tuple[LongTermMemoryStore, Path, Path]:
    workspace = tmp_path / "ws"
    memory_dir = workspace / "memory"
    memory_dir.mkdir(parents=True)
    note = memory_dir / "2026-01-01.md"
    note.write_text(_BODY + "\n", encoding="utf-8")
    os.utime(note, (mtime, mtime))

    store = LongTermMemoryStore(
        db_path=tmp_path / "memory.db",
        recall_ttl_days=_TTL_DAYS if remember_ttl else 0,
    )
    await store.initialize()
    await store.index_file(
        path=f"memory/{note.name}",
        content=note.read_text(encoding="utf-8"),
        source=MemorySource.memory,
        mtime=mtime,
    )
    return store, workspace, note


async def test_identical_save_is_deduplicated(tmp_path: Path) -> None:
    workspace = tmp_path / "ws"
    store = LongTermMemoryStore(db_path=tmp_path / "memory.db")
    await store.initialize()
    try:
        memory_save = _save_handler(workspace, store)

        first = await memory_save(content=_BODY, path="memory/2026-11-15.md")
        second = await memory_save(
            content=f"  {_BODY.upper()}\n\n",
            path="memory/2026-11-15.md",
        )

        assert json.loads(first)["status"] == "saved"
        duplicate = json.loads(second)
        assert duplicate["status"] == "duplicate"
        assert duplicate["entry_id"] == "memory/2026-11-15.md"
        assert "已存在" in duplicate["message"]
        assert len(_memory_files(workspace)) == 1
    finally:
        await store.close()


async def test_duplicate_is_detected_inside_a_multi_entry_file(tmp_path: Path) -> None:
    """A file accumulates entries; an identical body must still be deduplicated."""

    workspace = tmp_path / "ws"
    store = LongTermMemoryStore(db_path=tmp_path / "memory.db")
    await store.initialize()
    try:
        memory_save = _save_handler(workspace, store)
        second_note = "Rotate the staging database credentials every 90 days."

        await memory_save(content=_BODY, path="memory/2026-11-15.md")
        await memory_save(content=second_note, path="memory/2026-11-15.md")

        note_file = workspace / "memory" / "2026-11-15.md"
        assert second_note in note_file.read_text(encoding="utf-8")

        repeat = await memory_save(
            content=f"{_BODY}",
            path="memory/2026-11-15.md",
        )

        payload = json.loads(repeat)
        assert payload["status"] == "duplicate", payload
        assert "已存在" in payload["message"]
        text = note_file.read_text(encoding="utf-8")
        assert text.count("release train deploys every second Tuesday") == 1
    finally:
        await store.close()


async def test_near_duplicate_is_written_and_reported(tmp_path: Path) -> None:
    workspace = tmp_path / "ws"
    store = LongTermMemoryStore(db_path=tmp_path / "memory.db")
    await store.initialize()
    try:
        memory_save = _save_handler(workspace, store)

        await memory_save(content=_BODY, path="memory/2026-11-15.md")
        changed = _BODY.replace("second Tuesday", "first Wednesday")
        second = await memory_save(
            content=changed,
            path="memory/2026-11-15-release.md",
        )

        payload = json.loads(second)
        assert payload["status"] == "saved"
        assert payload["near_duplicate"]["path"] == "memory/2026-11-15.md"
        assert payload["near_duplicate"]["similarity"] >= 0.8
        assert len(_memory_files(workspace)) == 2
    finally:
        await store.close()


async def test_expired_entries_are_not_recalled_but_not_deleted(
    tmp_path: Path,
) -> None:
    old = time.time() - 200 * 86400
    store, _workspace, note = await _store_with_note(
        tmp_path, mtime=old, remember_ttl=True
    )
    try:
        with structlog.testing.capture_logs() as captured:
            results, _mode = await store.search(
                "release train deploys", max_results=5, min_score=0.0
            )

        assert results == []
        assert note.exists()
        ttl_events = [event for event in captured if event.get("event") == "memory.ttl_expired"]
        assert len(ttl_events) == 1
        assert ttl_events[0]["expired"] == 1
        assert ttl_events[0]["horizon_days"] == _TTL_DAYS
        assert ttl_events[0]["query_kind"] == "search"
    finally:
        await store.close()


async def test_fresh_entries_are_recalled(tmp_path: Path) -> None:
    store, _workspace, _note = await _store_with_note(
        tmp_path, mtime=time.time(), remember_ttl=True
    )
    try:
        with structlog.testing.capture_logs() as captured:
            results, _mode = await store.search(
                "release train deploys", max_results=5, min_score=0.0
            )

        assert [result.path for result in results] == ["memory/2026-01-01.md"]
        assert not any(
            event.get("event") == "memory.ttl_expired" for event in captured
        )
    finally:
        await store.close()


async def test_prune_is_off_by_default(tmp_path: Path) -> None:
    workspace = tmp_path / "ws"
    memory_dir = workspace / "memory"
    memory_dir.mkdir(parents=True)
    note = memory_dir / "2026-01-01.md"
    note.write_text(_BODY + "\n", encoding="utf-8")
    old = time.time() - 200 * 86400
    os.utime(note, (old, old))

    store = LongTermMemoryStore(db_path=tmp_path / "memory.db")
    await store.initialize()
    try:
        disabled = MemorySyncManager(
            store=store,
            workspace_dir=workspace,
            memory_dir=memory_dir,
            ttl_days=_TTL_DAYS,
            retention_prune_enabled=False,
            ttl_sweep_interval_minutes=60.0,
        )
        await disabled._do_ttl_sweep()
        assert note.exists()

        enabled = MemorySyncManager(
            store=store,
            workspace_dir=workspace,
            memory_dir=memory_dir,
            ttl_days=_TTL_DAYS,
            retention_prune_enabled=True,
            ttl_sweep_interval_minutes=60.0,
        )
        await enabled._do_ttl_sweep()
        assert not note.exists()
    finally:
        await store.close()
