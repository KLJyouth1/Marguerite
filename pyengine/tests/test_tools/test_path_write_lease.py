from __future__ import annotations

import asyncio
import json

import pytest

from opensquilla.tools import path_lease
from opensquilla.tools.builtin import filesystem as fs
from opensquilla.tools.types import (
    CallerKind,
    RetryableToolInputError,
    ToolContext,
    ToolError,
    current_tool_context,
)


def _ctx(workspace, *, session_key: str, caller_kind=CallerKind.SUBAGENT, depth: int = 1):
    return ToolContext(
        caller_kind=caller_kind,
        subagent_depth=depth,
        session_key=session_key,
        task_id="task-1",
        workspace_dir=str(workspace),
        run_mode="full",
    )


@pytest.fixture(autouse=True)
def _reset_leases():
    path_lease.reset_path_leases()
    yield
    path_lease.reset_path_leases()


@pytest.mark.asyncio
async def test_second_holder_is_rejected_with_readable_reason(tmp_path) -> None:
    target = tmp_path / "shared.txt"
    target.write_text("initial\n", encoding="utf-8")

    holder = _ctx(tmp_path, session_key="subagent:first")
    waiter = _ctx(tmp_path, session_key="subagent:second")

    token = current_tool_context.set(holder)
    try:
        async with path_lease.path_write_lease(str(target)):
            current_tool_context.reset(token)
            token = current_tool_context.set(waiter)
            with pytest.raises(ToolError) as excinfo:
                async with path_lease.path_write_lease(str(target), timeout_seconds=0.05):
                    pass
    finally:
        current_tool_context.reset(token)

    message = str(excinfo.value)
    assert "is being edited by" in message
    assert "subagent:first" in message
    assert "different file" in message


@pytest.mark.asyncio
async def test_lease_serialises_instead_of_overlapping(tmp_path) -> None:
    target = tmp_path / "shared.txt"
    target.write_text("initial\n", encoding="utf-8")
    order: list[str] = []

    holder = _ctx(tmp_path, session_key="subagent:first")
    waiter = _ctx(tmp_path, session_key="subagent:second")

    async def _hold_first() -> None:
        token = current_tool_context.set(holder)
        try:
            async with path_lease.path_write_lease(str(target)):
                order.append("first-enter")
                await asyncio.sleep(0.05)
                order.append("first-exit")
        finally:
            current_tool_context.reset(token)

    async def _take_second() -> None:
        await asyncio.sleep(0.01)
        token = current_tool_context.set(waiter)
        try:
            async with path_lease.path_write_lease(str(target), timeout_seconds=5):
                order.append("second-enter")
        finally:
            current_tool_context.reset(token)

    await asyncio.gather(_hold_first(), _take_second())

    assert order == ["first-enter", "first-exit", "second-enter"]


@pytest.mark.asyncio
async def test_stale_second_subagent_write_is_rejected_not_silently_overwritten(tmp_path) -> None:
    target = tmp_path / "notes.md"
    target.write_text("line-0\n", encoding="utf-8")

    first = _ctx(tmp_path, session_key="subagent:a")
    second = _ctx(tmp_path, session_key="subagent:b")

    async def _read(ctx: ToolContext) -> str:
        token = current_tool_context.set(ctx)
        try:
            return await fs.read_file("notes.md")
        finally:
            current_tool_context.reset(token)

    # Both children read the same original bytes.
    assert "line-0" in await _read(first)
    assert "line-0" in await _read(second)

    token = current_tool_context.set(first)
    try:
        await fs.edit_file("notes.md", old_text="line-0", new_text="line-A")
    finally:
        current_tool_context.reset(token)

    token = current_tool_context.set(second)
    try:
        with pytest.raises(RetryableToolInputError) as excinfo:
            await fs.edit_file("notes.md", old_text="line-0", new_text="line-B")
    finally:
        current_tool_context.reset(token)

    assert "changed since it was read" in str(excinfo.value)
    # The first writer's edit survives: nothing was silently overwritten.
    assert target.read_text(encoding="utf-8") == "line-A\n"


@pytest.mark.asyncio
async def test_owner_full_access_still_edits_without_prior_read(tmp_path) -> None:
    target = tmp_path / "owner.md"
    target.write_text("keep\n", encoding="utf-8")

    owner = _ctx(
        tmp_path,
        session_key="webchat:owner",
        caller_kind=CallerKind.AGENT,
        depth=0,
    )

    token = current_tool_context.set(owner)
    try:
        await fs.edit_file("owner.md", old_text="keep", new_text="changed")
    finally:
        current_tool_context.reset(token)

    assert target.read_text(encoding="utf-8") == "changed\n"


_LEASED_TOOL_CASES = [
    (
        "write_file",
        {"path": "shared.md", "content": "x"},
        {"path": {"type": "string"}, "content": {"type": "string"}},
        ["path"],
    ),
    (
        "edit_file",
        {"path": "shared.md", "old_text": "a", "new_text": "b"},
        {
            "path": {"type": "string"},
            "old_text": {"type": "string"},
            "new_text": {"type": "string"},
        },
        ["path"],
    ),
    (
        "edit_source",
        {"path": "shared.py", "expected_revision": "rev-1", "edits": []},
        {
            "path": {"type": "string"},
            "expected_revision": {"type": "string"},
            "edits": {"type": "array"},
        },
        ["path"],
    ),
    (
        "create_source",
        {"path": "shared.py", "content": "x"},
        {"path": {"type": "string"}, "content": {"type": "string"}},
        ["path"],
    ),
]


@pytest.mark.parametrize("tool_name,arguments,parameters,required", _LEASED_TOOL_CASES)
@pytest.mark.asyncio
async def test_dispatch_acquires_the_path_lease_for_every_leased_write_tool(
    monkeypatch, tmp_path, tool_name, arguments, parameters, required
) -> None:
    """Wiring: each leased write tool goes through the lease on the dispatch path."""

    from opensquilla.tool_boundary import ToolCall
    from opensquilla.tools.dispatch import build_tool_handler
    from opensquilla.tools.registry import ToolRegistry
    from opensquilla.tools.types import ToolSpec

    called: list[str] = []

    async def _fake(**kwargs) -> str:
        called.append(tool_name)
        return "ok"

    registry = ToolRegistry()
    registry.register(
        ToolSpec(
            name=tool_name,
            description="fake write",
            parameters=parameters,
            required=required,
        ),
        _fake,
    )

    handler = build_tool_handler(
        registry,
        _ctx(tmp_path, session_key="webchat:owner", caller_kind=CallerKind.AGENT, depth=0),
    )
    target = str(tmp_path / arguments["path"])
    monkeypatch.setattr(path_lease, "DEFAULT_LEASE_TIMEOUT_SECONDS", 0.05)

    token = current_tool_context.set(_ctx(tmp_path, session_key="subagent:other"))
    try:
        async with path_lease.path_write_lease(target):
            result = await handler(
                ToolCall(
                    tool_use_id=f"lease-{tool_name}",
                    tool_name=tool_name,
                    arguments=dict(arguments),
                )
            )
    finally:
        current_tool_context.reset(token)

    assert called == [], f"{tool_name} reached the handler while another writer held the lease"
    assert "is being edited by" in result.content


@pytest.mark.asyncio
async def test_write_file_full_access_for_subagent_requires_fresh_read(tmp_path) -> None:
    target = tmp_path / "report.md"
    target.write_text("draft\n", encoding="utf-8")
    child = _ctx(tmp_path, session_key="subagent:writer")

    token = current_tool_context.set(child)
    try:
        with pytest.raises(RetryableToolInputError) as excinfo:
            await fs.write_file("report.md", content="replacement\n")
        assert "must read existing workspace file" in str(excinfo.value)

        assert "draft" in await fs.read_file("report.md")
        await fs.write_file("report.md", content="replacement\n")
    finally:
        current_tool_context.reset(token)

    assert target.read_text(encoding="utf-8") == "replacement\n"
