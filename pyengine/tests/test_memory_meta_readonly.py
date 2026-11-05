from __future__ import annotations

import sqlite3

import pytest

from opensquilla.compat import aiosqlite
from opensquilla.memory.embedding import NullEmbeddingProvider
from opensquilla.memory.meta import MemoryIndexMeta
from opensquilla.memory.store import LongTermMemoryStore


@pytest.mark.asyncio
async def test_provider_meta_change_preserves_index_and_enters_read_only() -> None:
    store = LongTermMemoryStore(":memory:", embedding_provider=NullEmbeddingProvider())
    store._db = await aiosqlite.connect(":memory:")  # type: ignore[assignment]
    try:
        await store._ensure_schema()
        store._fts_available = True
        assert await store.index_file("MEMORY.md", "alpha memory must survive") == 1
        old_meta = MemoryIndexMeta(
            model="text-embedding-3-small",
            provider="openai",
            chunk_tokens=400,
            chunk_overlap=50,
            vector_dims=None,
            fts_tokenizer="unicode61",
            sources=["memory"],
            provider_fingerprint="fp-old",
        )
        await store._db.execute(  # type: ignore[union-attr]
            "INSERT OR REPLACE INTO meta (key, value) VALUES (?, ?)",
            ("memory_provider_meta", old_meta.to_json()),
        )
        await store._db.commit()  # type: ignore[union-attr]

        error: RuntimeError | None = None
        try:
            await store._check_meta_and_reindex()
        except RuntimeError as exc:
            error = exc

        counts = []
        for table in ("files", "chunks", "chunks_fts"):
            async with store._db.execute(f"SELECT COUNT(*) FROM {table}") as cur:  # type: ignore[union-attr]
                counts.append((await cur.fetchone())[0])
        assert tuple(counts) == (1, 1, 1), "provider 变化不得清空既有索引"
        assert error is not None and "MEMORY_READ_ONLY" in str(error)
        assert store.read_only

        async with store._db.execute(  # type: ignore[union-attr]
            "SELECT value FROM meta WHERE key='memory_provider_meta'"
        ) as cur:
            assert (await cur.fetchone())[0] == old_meta.to_json()

        results, _ = await store.search("alpha memory", max_results=3)
        assert results, "只读模式必须保留既有内容检索"
        with pytest.raises(RuntimeError, match="MEMORY_READ_ONLY"):
            await store.index_file("OTHER.md", "must not write")
        with pytest.raises(RuntimeError, match="MEMORY_READ_ONLY"):
            await store.rebuild()
        with pytest.raises(sqlite3.OperationalError, match="readonly"):
            await store._db.execute("DELETE FROM chunks")  # type: ignore[union-attr]
        health = await store.health()
        assert health["read_only"] is True
        assert health["error_code"] == "MEMORY_READ_ONLY"
    finally:
        await store._db.close()  # type: ignore[union-attr]
