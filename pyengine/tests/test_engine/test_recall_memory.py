"""Contract: per-turn automatic memory recall is bounded, gated, and observable."""

from __future__ import annotations

import logging
from types import SimpleNamespace
from typing import Any

import pytest

from opensquilla.engine.pipeline import TurnContext
from opensquilla.engine.steps.recall_memory import (
    DEFAULT_MAX_CHARS,
    recall_memory,
    render_recall_block,
)


class _Result:
    def __init__(self, text: str, score: float | None = None) -> None:
        self.text = text
        self.snippet = text[:80]
        if score is not None:
            self.score = score


class _Retriever:
    def __init__(self, results: list[_Result]) -> None:
        self.results = results
        self.calls: list[tuple[str, Any]] = []

    async def search(self, query: str, opts: Any = None, *, intent: Any = None):
        self.calls.append((query, opts))
        return list(self.results)


def _ctx(
    *,
    results: list[_Result],
    session_key: str = "webchat:session-1",
    query: str = "how did we configure the pdf export pipeline last week",
    enabled: bool = True,
    top_k: int = 3,
    max_chars: int = DEFAULT_MAX_CHARS,
    prompt: str | tuple[str, str] = "BASE PROMPT",
) -> tuple[TurnContext, _Retriever]:
    retriever = _Retriever(results)
    ctx = TurnContext(
        message=query,
        session_key=session_key,
        config=SimpleNamespace(),
        provider=None,
        model="",
        tool_defs=[],
        system_prompt=prompt,
        raw_message=query,
        memory_retriever=retriever,
        memory_config=SimpleNamespace(
            auto_recall_enabled=enabled,
            auto_recall_top_k=top_k,
            auto_recall_max_chars=max_chars,
        ),
    )
    return ctx, retriever


def _suffix(ctx: TurnContext) -> str:
    assert isinstance(ctx.system_prompt, tuple)
    return ctx.system_prompt[1]


@pytest.mark.asyncio
async def test_hit_appends_bounded_block_and_logs_once(capsys) -> None:
    results = [_Result("alpha " * 8), _Result("beta " * 8), _Result("gamma " * 8)]
    ctx, retriever = _ctx(results=results)

    out = await recall_memory(ctx)

    captured = capsys.readouterr().out
    suffix = _suffix(out)
    assert "## Relevant Memory" in suffix
    assert "BASE PROMPT" == out.system_prompt[0]
    assert out.metadata["recall_memory_chars"] == len(suffix)
    assert out.metadata["recall_memory_chars"] <= DEFAULT_MAX_CHARS
    assert out.metadata["recall_memory_hits"] == 3
    assert len(retriever.calls) == 1
    assert captured.count("memory.auto_recall") == 1
    assert "hits=3" in captured


@pytest.mark.asyncio
async def test_miss_leaves_prompt_untouched_and_logs_nothing(capsys) -> None:
    ctx, retriever = _ctx(results=[])

    out = await recall_memory(ctx)

    assert out.system_prompt == "BASE PROMPT"
    assert out.metadata["recall_memory__applied"] is False
    assert "memory.auto_recall" not in capsys.readouterr().out
    assert len(retriever.calls) == 1


@pytest.mark.asyncio
async def test_switch_off_never_calls_the_retriever() -> None:
    ctx, retriever = _ctx(results=[_Result("alpha")], enabled=False)

    out = await recall_memory(ctx)

    assert out.system_prompt == "BASE PROMPT"
    assert out.metadata["recall_memory__applied"] is False
    assert retriever.calls == []


@pytest.mark.asyncio
async def test_subagent_sessions_do_not_recall() -> None:
    ctx, retriever = _ctx(
        results=[_Result("alpha")],
        session_key="agent:main:subagent:child-1",
    )

    out = await recall_memory(ctx)

    assert out.system_prompt == "BASE PROMPT"
    assert retriever.calls == []


@pytest.mark.asyncio
async def test_short_query_skips_retrieval() -> None:
    ctx, retriever = _ctx(results=[_Result("alpha")], query="hi")

    out = await recall_memory(ctx)

    assert out.system_prompt == "BASE PROMPT"
    assert retriever.calls == []


@pytest.mark.asyncio
async def test_top_k_caps_entries_and_search_width() -> None:
    results = [_Result(f"entry-{index} " * 20) for index in range(6)]
    ctx, retriever = _ctx(results=results, top_k=3, max_chars=4000)

    out = await recall_memory(ctx)

    assert retriever.calls[0][1].max_results == 3
    assert out.metadata["recall_memory_hits"] == 3
    assert "entry-3" not in _suffix(out)


def test_render_block_marks_truncation_and_respects_the_cap() -> None:
    block, kept = render_recall_block([_Result("x" * 2000)], max_chars=400)

    assert kept == 1
    assert len(block) <= 400
    assert block.rstrip().endswith("…")


def test_render_block_returns_empty_for_no_results() -> None:
    assert render_recall_block([], max_chars=800) == ("", 0)


def test_config_defaults_are_bounded_and_enabled() -> None:
    from opensquilla.gateway.config import MemoryConfig

    memory = MemoryConfig()
    assert memory.auto_recall_enabled is True
    assert memory.auto_recall_top_k == 3
    assert memory.auto_recall_max_chars == 800
    assert memory.auto_recall_min_score == 0.58


@pytest.mark.asyncio
async def test_results_below_the_injection_floor_are_dropped() -> None:
    results = [
        _Result("kept entry " * 6, score=0.72),
        _Result("dropped entry " * 6, score=0.41),
    ]
    ctx, retriever = _ctx(results=results)

    out = await recall_memory(ctx)

    suffix = _suffix(out)
    assert "kept entry" in suffix
    assert "dropped entry" not in suffix
    assert out.metadata["recall_memory_hits"] == 1
    assert retriever.calls[0][1].min_score == 0.58


@pytest.mark.asyncio
async def test_all_results_below_the_floor_produce_no_injection(capsys) -> None:
    ctx, retriever = _ctx(results=[_Result("weak match " * 8, score=0.36)])

    out = await recall_memory(ctx)

    assert out.system_prompt == "BASE PROMPT"
    assert out.metadata["recall_memory__applied"] is False
    assert "memory.auto_recall" not in capsys.readouterr().out
    assert len(retriever.calls) == 1
