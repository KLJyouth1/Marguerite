from __future__ import annotations

import asyncio
import os
import sqlite3
from datetime import UTC, datetime
from pathlib import Path
from types import SimpleNamespace

import pytest

from opensquilla.compat import aiosqlite
from opensquilla.memory.dream.curated_apply import apply_promotion_patch
from opensquilla.memory.dream.evidence import (
    promotion_evidence_path,
    update_promotion_evidence,
)
from opensquilla.memory.dream.models import (
    PromotionPatch,
    PromotionPatchOperation,
    RawDreamCandidate,
)
from opensquilla.memory.dream.runner import Dream, DreamResult
from opensquilla.memory.store import LongTermMemoryStore, MemoryReadOnlyError
from opensquilla.memory.sync_manager import MemorySyncManager
from opensquilla.memory.turn_capture import TurnCaptureService


def _candidate() -> RawDreamCandidate:
    text = "User prefers durable state writes."
    return RawDreamCandidate(
        agent_id="main",
        source_path="memory/note.md",
        source_kind="memory_file",
        source_mtime_ns=100,
        source_size=len(text),
        snippet=text,
        snippet_sha256="",
        claim_sha256="",
        source_day="2026-05-22",
        signal_kind="positive",
    )


def _patch() -> PromotionPatch:
    return PromotionPatch(
        operations=[
            PromotionPatchOperation(
                op="upsert",
                candidate_ids=["c1"],
                section="User Preferences",
                memory_id="mem_durable_writes",
                text="- User prefers durable state writes.",
            )
        ]
    )


@pytest.mark.asyncio
async def test_schema_mismatch_preserves_rows_and_enables_query_only() -> None:
    store = LongTermMemoryStore(":memory:")
    store._db = await aiosqlite.connect(":memory:")  # type: ignore[assignment]
    try:
        await store._ensure_schema()
        store._fts_available = True
        assert await store.index_file("MEMORY.md", "durable memory") == 1
        await store._db.execute(  # type: ignore[union-attr]
            "UPDATE meta SET value = 'v1' WHERE key = 'memory_index_meta_v1'"
        )
        await store._db.commit()  # type: ignore[union-attr]

        with pytest.raises(MemoryReadOnlyError, match="MEMORY_READ_ONLY"):
            await store._ensure_schema()

        assert store.read_only
        for table in ("files", "chunks", "chunks_fts"):
            async with store._db.execute(f"SELECT COUNT(*) FROM {table}") as cur:  # type: ignore[union-attr]
                assert (await cur.fetchone())[0] == 1
        async with store._db.execute(  # type: ignore[union-attr]
            "SELECT value FROM meta WHERE key = 'memory_index_meta_v1'"
        ) as cur:
            assert (await cur.fetchone())[0] == "v1"
        with pytest.raises(sqlite3.OperationalError, match="readonly"):
            await store._db.execute("DELETE FROM chunks")  # type: ignore[union-attr]
    finally:
        await store._db.close()  # type: ignore[union-attr]


@pytest.mark.asyncio
async def test_read_only_index_is_recoverable_only_when_explicitly_requested(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    from opensquilla.memory.store import REINDEX_ENV

    db = tmp_path / "memory.db"
    seed = LongTermMemoryStore(str(db))
    await seed.initialize()
    assert await seed.index_file("MEMORY.md", "durable memory") == 1
    await seed._db.execute(  # type: ignore[union-attr]
        "UPDATE meta SET value = 'v1' WHERE key = 'memory_index_meta_v1'"
    )
    await seed._db.commit()  # type: ignore[union-attr]
    await seed._db.close()  # type: ignore[union-attr]

    # 默认仍然 fail-closed：没有显式意图就不归档、不重建。
    failing = LongTermMemoryStore(str(db))
    with pytest.raises(MemoryReadOnlyError, match="MEMORY_READ_ONLY"):
        await failing.initialize()
    assert failing.read_only
    await failing._db.close()  # type: ignore[union-attr]
    assert list(tmp_path.glob("memory.db.readonly-*.bak")) == []

    # 显式置位环境变量后：旧索引改名归档，新索引可写。
    monkeypatch.setenv(REINDEX_ENV, "1")
    rebuilt = LongTermMemoryStore(str(db))
    await rebuilt.initialize()
    assert not rebuilt.read_only
    assert REINDEX_ENV not in os.environ
    backups = list(tmp_path.glob("memory.db.readonly-*.bak"))
    assert len(backups) == 1
    assert await rebuilt.index_file("MEMORY.md", "durable memory") == 1
    health = await rebuilt.health()
    assert health["read_only"] is False
    await rebuilt._db.close()  # type: ignore[union-attr]


@pytest.mark.asyncio
async def test_read_only_health_reports_operator_remediation() -> None:
    from opensquilla.memory.store import REINDEX_ENV

    store = LongTermMemoryStore(":memory:")
    store._db = await aiosqlite.connect(":memory:")  # type: ignore[assignment]
    store._read_only_reason = "schema_version_mismatch"
    try:
        health = await store.health()
        assert health["error_code"] == "MEMORY_READ_ONLY"
        assert REINDEX_ENV in health["remediation"]
    finally:
        await store._db.close()  # type: ignore[union-attr]


def test_corrupt_dream_evidence_is_not_overwritten(tmp_path: Path) -> None:
    path = promotion_evidence_path(tmp_path)
    path.parent.mkdir(parents=True, exist_ok=True)
    original = b"{not json\n"
    path.write_bytes(original)

    with pytest.raises(RuntimeError, match="refusing to overwrite"):
        update_promotion_evidence(tmp_path, [_candidate()], now_iso="2026-05-22T00:00:00Z")

    assert path.read_bytes() == original


def test_dream_evidence_uses_unique_atomic_temp_files(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    import opensquilla.memory.archive as archive

    path = promotion_evidence_path(tmp_path)
    temporary_names: list[str] = []
    real_replace = archive.os.replace

    def record_replace(src, dst):  # type: ignore[no-untyped-def]
        if Path(dst) == path:
            temporary_names.append(Path(src).name)
        return real_replace(src, dst)

    monkeypatch.setattr(archive.os, "replace", record_replace)
    update_promotion_evidence(tmp_path, [_candidate()], now_iso="2026-05-22T00:00:00Z")
    update_promotion_evidence(tmp_path, [_candidate()], now_iso="2026-05-22T01:00:00Z")

    assert len(temporary_names) == 2
    assert temporary_names[0] != temporary_names[1]
    assert list(path.parent.glob("*.tmp")) == []


def test_curated_memory_replace_failure_preserves_original(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    import opensquilla.memory.archive as archive

    memory_path = tmp_path / "MEMORY.md"
    original = b"# Original memory\n"
    memory_path.write_bytes(original)
    real_replace = archive.os.replace

    def fail_replace(src, dst):  # type: ignore[no-untyped-def]
        if Path(dst) == memory_path:
            raise OSError("replace blocked")
        return real_replace(src, dst)

    monkeypatch.setattr(archive.os, "replace", fail_replace)
    with pytest.raises(OSError, match="replace blocked"):
        apply_promotion_patch(tmp_path, _patch(), dry_run=False)

    assert memory_path.read_bytes() == original
    assert list(tmp_path.glob("*.tmp")) == []


@pytest.mark.asyncio
async def test_turn_capture_replace_failure_preserves_original(
    tmp_path: Path, monkeypatch: pytest.MonkeyPatch
) -> None:
    import opensquilla.memory.archive as archive

    turns_dir = tmp_path / "state" / "turns"
    capture_path = turns_dir / "agent-main-main" / "2026-05-14.md"
    capture_path.parent.mkdir(parents=True, exist_ok=True)
    original = b"# Original capture\n"
    capture_path.write_bytes(original)
    service = TurnCaptureService(workspace_dir=tmp_path, turns_dir=turns_dir)
    real_replace = archive.os.replace

    def fail_replace(src, dst):  # type: ignore[no-untyped-def]
        if Path(dst) == capture_path:
            raise OSError("replace blocked")
        return real_replace(src, dst)

    monkeypatch.setattr(archive.os, "replace", fail_replace)
    with pytest.raises(OSError, match="replace blocked"):
        await service.capture_turn(
            session_key="agent:main:main",
            session_id="sess-1",
            user_text="new turn",
            assistant_text="",
            captured_at=datetime(2026, 5, 14, 3, 0, tzinfo=UTC),
        )

    assert capture_path.read_bytes() == original
    assert list(capture_path.parent.glob("*.tmp")) == []


@pytest.mark.asyncio
async def test_dream_run_serializes_on_injected_session_lock(tmp_path: Path) -> None:
    dream = Dream(
        workspace=tmp_path,
        provider=None,
        session_lock=asyncio.Lock(),
        config=SimpleNamespace(),
    )
    active = 0
    max_active = 0

    async def fake_consolidation() -> DreamResult:
        nonlocal active, max_active
        active += 1
        max_active = max(max_active, active)
        await asyncio.sleep(0.01)
        active -= 1
        return DreamResult()

    dream._run_evidence_consolidation = fake_consolidation  # type: ignore[method-assign]
    await asyncio.gather(dream.run(), dream.run())

    assert max_active == 1


class _FlakyIndexStore:
    def __init__(self) -> None:
        self.calls = 0
        self.indexed: list[str] = []

    async def index_file(self, *, path: str, content: str, source: object) -> int:
        self.calls += 1
        if self.calls == 1:
            raise RuntimeError("temporary index failure")
        self.indexed.append(path)
        return 1

    async def remove_file(self, path: str) -> None:
        return None


@pytest.mark.asyncio
async def test_sync_requeues_failed_index_for_next_sync(tmp_path: Path) -> None:
    workspace = tmp_path / "workspace"
    memory = workspace / "memory"
    memory.mkdir(parents=True)
    (workspace / "MEMORY.md").write_text("root\n", encoding="utf-8")
    store = _FlakyIndexStore()
    manager = MemorySyncManager(store=store, workspace_dir=workspace, memory_dir=memory)

    await manager.sync(reason="manual")
    assert manager._dirty is True
    assert manager._pending_changes == {"MEMORY.md"}

    await manager.sync(reason="search")
    assert store.indexed == ["MEMORY.md"]
    assert manager._pending_changes == set()
    assert manager._dirty is False


@pytest.mark.asyncio
async def test_sync_calls_are_serialized(tmp_path: Path) -> None:
    manager = MemorySyncManager(
        store=_FlakyIndexStore(),
        workspace_dir=tmp_path,
        memory_dir=tmp_path / "memory",
    )
    active = 0
    max_active = 0

    async def fake_file_sync(**kwargs: object) -> set[str]:
        nonlocal active, max_active
        active += 1
        max_active = max(max_active, active)
        await asyncio.sleep(0.01)
        active -= 1
        return set()

    manager._do_file_sync = fake_file_sync  # type: ignore[method-assign]
    await asyncio.gather(*(manager.sync(reason="manual") for _ in range(4)))

    assert max_active == 1
