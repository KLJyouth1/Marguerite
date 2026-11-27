"""End-to-end subagent coordination tests.

These drive the real production code paths for spawning, concurrent file edits,
completion announce, parent wake, and yield. Only three layers are doubled:

* the session manager / storage (rows, transcripts, create/append/finish),
* the task runtime (``enqueue`` / ``send``),
* the LLM (never invoked: children are represented by their tool calls).

Everything else — ``sessions_spawn``, ``sessions_yield``, the filesystem
read/write dispatch path with its write lease and fresh-read guard, and
``announce_subagent_completion`` — is the real implementation.
"""

from __future__ import annotations

import json
from pathlib import Path
from types import SimpleNamespace

import pytest

import opensquilla.gateway.subagent_announce as subagent_announce_module
import opensquilla.tools.builtin  # noqa: F401  (registers the builtin tools)
from opensquilla.gateway.subagent_announce import announce_subagent_completion
from opensquilla.gateway.task_runtime import SubagentCompletionEvent
from opensquilla.session.models import AgentTaskStatus
from opensquilla.tool_boundary import ToolCall
from opensquilla.tools import path_lease
from opensquilla.tools.builtin import sessions as sessions_tool
from opensquilla.tools.dispatch import build_tool_handler
from opensquilla.tools.registry import get_default_registry
from opensquilla.tools.types import CallerKind, ToolContext, current_tool_context

PARENT = "webchat:parent"
PARENT_TASK = "task-parent"


# ---------------------------------------------------------------------------
# Doubles: storage + task transport only
# ---------------------------------------------------------------------------


class _SessionRow:
    def __init__(
        self,
        session_key: str,
        *,
        spawned_by: str | None,
        parent_session_key: str | None,
        agent_id: str = "main",
        origin: dict | None = None,
    ) -> None:
        self.session_key = session_key
        self.spawned_by = spawned_by
        self.parent_session_key = parent_session_key
        self.agent_id = agent_id
        self.status = "running"
        self.origin = origin or {}


class _SessionManager:
    """In-memory stand-in for ``SessionManager`` (storage layer only)."""

    has_agent_registry = False

    def __init__(self) -> None:
        self.rows: list[_SessionRow] = []
        self.created: list[dict] = []
        self.messages: list[tuple[str, str, str, dict | None]] = []
        self.transcripts: dict[str, list[tuple[str, str]]] = {}

    async def get_agent_config(self, agent_id: str) -> dict | None:
        return {"id": agent_id, "enabled": True}

    async def get_current_session(self):
        return None

    async def get_session(self, session_key: str):
        for row in self.rows:
            if row.session_key == session_key:
                return row
        return SimpleNamespace(
            session_key=session_key,
            status="running",
            workspace_id=None,
            origin={},
            last_channel=None,
            last_to=None,
        )

    async def list_sessions(
        self,
        agent_id=None,
        status=None,
        limit=100,
        offset=0,
        spawned_by=None,
    ):
        rows = list(self.rows)
        if spawned_by is not None:
            rows = [row for row in rows if row.spawned_by == spawned_by]
        if status is not None:
            rows = [row for row in rows if row.status == status]
        return rows[offset : offset + limit]

    async def create(self, **kwargs):
        self.created.append(dict(kwargs))
        self.rows.append(
            _SessionRow(
                kwargs["session_key"],
                spawned_by=kwargs.get("spawned_by"),
                parent_session_key=kwargs.get("parent_session_key"),
                agent_id=kwargs.get("agent_id") or "main",
                origin=kwargs.get("origin"),
            )
        )

    async def append_message(
        self,
        key: str,
        *,
        role: str,
        content: str,
        provenance: dict | None = None,
    ) -> SimpleNamespace:
        self.messages.append((key, role, content, provenance))
        self.transcripts.setdefault(key, []).append((role, content))
        return SimpleNamespace(message_id=f"message-{len(self.messages)}")

    async def read_transcript(self, session_key: str, limit: int = 50):
        rows = self.transcripts.get(session_key, [])
        return [
            SimpleNamespace(role=role, content=content)
            for role, content in rows[-limit:]
        ]

    async def finish(self, session_key: str, *, status) -> None:
        for row in self.rows:
            if row.session_key == session_key:
                row.status = str(status)


class _TaskRuntime:
    """Records enqueued child work and parent wakes (transport layer only)."""

    def __init__(self) -> None:
        self.enqueued: list[dict] = []
        self.sent: list[tuple[str, str, dict | None]] = []

    async def enqueue(
        self,
        envelope,
        message,
        mode="followup",
        run_kind="default",
        *,
        task_id=None,
        provider_request_correlation=None,
    ):
        self.enqueued.append(
            {
                "envelope": envelope,
                "message": message,
                "mode": mode,
                "run_kind": run_kind,
                "task_id": task_id,
                "provider_request_correlation": provider_request_correlation,
            }
        )
        return SimpleNamespace(task_id=task_id or "task-stub")

    async def send(self, session_key: str, message: str, provenance: dict | None = None):
        self.sent.append((session_key, message, provenance))
        return SimpleNamespace(task_id=f"wake-{len(self.sent)}")


# ---------------------------------------------------------------------------
# Contexts
# ---------------------------------------------------------------------------


def _parent_ctx() -> ToolContext:
    return ToolContext(
        is_owner=True,
        caller_kind=CallerKind.AGENT,
        session_key=PARENT,
        agent_id="main",
        task_id=PARENT_TASK,
        run_mode="full",
    )


def _child_ctx(workspace: Path, session_key: str) -> ToolContext:
    return ToolContext(
        is_owner=False,
        caller_kind=CallerKind.SUBAGENT,
        session_key=session_key,
        agent_id="main",
        workspace_dir=str(workspace),
        run_mode="full",
        subagent_depth=1,
    )


@pytest.fixture(autouse=True)
def _reset_subagent_globals():
    """Reset the process globals the tools/announce module rely on.

    ``subagent_announce`` has no dedicated tracker ``reset`` helper; the
    documented eviction hook is ``SpawnGroupTracker.evict(parent_session_key)``.
    """

    def _clear() -> None:
        sessions_tool.set_session_manager(None)
        sessions_tool.set_task_runtime(None)
        sessions_tool.set_gateway_config(None)
        sessions_tool.evict_spawn_lock(PARENT)
        subagent_announce_module.set_background_completion_manager(None)
        subagent_announce_module._tracker.evict(PARENT)
        path_lease.reset_path_leases()

    _clear()
    yield
    _clear()


async def _call_tool(
    handler,
    ctx: ToolContext,
    *,
    tool_use_id: str,
    tool_name: str,
    arguments: dict,
):
    token = current_tool_context.set(ctx)
    try:
        return await handler(
            ToolCall(
                tool_use_id=tool_use_id,
                tool_name=tool_name,
                arguments=dict(arguments),
            )
        )
    finally:
        current_tool_context.reset(token)


async def _spawn(manager: _SessionManager, runtime: _TaskRuntime, task: str) -> dict:
    sessions_tool.set_session_manager(manager)
    sessions_tool.set_task_runtime(runtime)
    token = current_tool_context.set(_parent_ctx())
    try:
        return json.loads(await sessions_tool.sessions_spawn(task=task))
    finally:
        current_tool_context.reset(token)


def _completion_event(child_session_key: str) -> SubagentCompletionEvent:
    return SubagentCompletionEvent(
        parent_session_key=PARENT,
        child_session_key=child_session_key,
        task_id=f"task-{child_session_key}",
        status=AgentTaskStatus.SUCCEEDED,
        terminal_reason="done",
        agent_id="main",
        parent_task_id=PARENT_TASK,
    )


# ---------------------------------------------------------------------------
# Test 1: two children on one file
# ---------------------------------------------------------------------------


async def test_two_spawned_children_editing_one_file_do_not_overwrite_each_other(
    tmp_path: Path,
) -> None:
    workspace = tmp_path / "workspace"
    workspace.mkdir()
    shared = workspace / "shared.md"
    shared.write_text("line-0\n", encoding="utf-8")

    manager = _SessionManager()
    runtime = _TaskRuntime()

    first = await _spawn(manager, runtime, "edit shared.md")
    second = await _spawn(manager, runtime, "edit shared.md")
    child_a = first["session_key"]
    child_b = second["session_key"]
    assert child_a != child_b
    assert len(runtime.enqueued) == 2
    assert {item["envelope"].session_key for item in runtime.enqueued} == {
        child_a,
        child_b,
    }

    registry = get_default_registry()
    ctx_a = _child_ctx(workspace, child_a)
    ctx_b = _child_ctx(workspace, child_b)
    handler_a = build_tool_handler(registry, ctx_a)
    handler_b = build_tool_handler(registry, ctx_b)

    # Both children read the same original bytes through the real read_file.
    read_a = await _call_tool(
        handler_a,
        ctx_a,
        tool_use_id="read-a",
        tool_name="read_file",
        arguments={"path": "shared.md"},
    )
    read_b = await _call_tool(
        handler_b,
        ctx_b,
        tool_use_id="read-b",
        tool_name="read_file",
        arguments={"path": "shared.md"},
    )
    assert read_a.is_error is False
    assert read_b.is_error is False
    assert "line-0" in read_a.content
    assert "line-0" in read_b.content

    # Child A lands a valid edit.
    edit_a = await _call_tool(
        handler_a,
        ctx_a,
        tool_use_id="edit-a",
        tool_name="edit_file",
        arguments={"path": "shared.md", "old_text": "line-0", "new_text": "line-A"},
    )
    assert edit_a.is_error is False, edit_a.content
    assert shared.read_text(encoding="utf-8") == "line-A\n"

    # Child B's edit is based on its stale read: it must be rejected, not
    # silently applied over A's bytes.
    edit_b = await _call_tool(
        handler_b,
        ctx_b,
        tool_use_id="edit-b",
        tool_name="edit_file",
        arguments={"path": "shared.md", "old_text": "line-0", "new_text": "line-B"},
    )
    assert edit_b.is_error is True
    # The rejection text must reach the model, not just an exception object.
    assert "changed since it was read" in edit_b.content
    payload = json.loads(edit_b.content)
    assert "changed since it was read" in payload["user_message"]
    assert shared.read_text(encoding="utf-8") == "line-A\n"

    # Children report results; then completions are announced through the real
    # announce path.
    await manager.append_message(child_a, role="assistant", content="child A finished")
    await manager.append_message(child_b, role="assistant", content="child B finished")

    await announce_subagent_completion(
        _completion_event(child_a),
        session_manager=manager,
        task_runtime=runtime,
    )
    assert runtime.sent == []  # sibling still pending

    await announce_subagent_completion(
        _completion_event(child_b),
        session_manager=manager,
        task_runtime=runtime,
    )

    assert len(runtime.sent) == 1
    target, message, provenance = runtime.sent[0]
    assert target == PARENT
    assert child_a in message
    assert child_b in message
    assert provenance is not None
    assert provenance["subagent_group_outcome"]["total"] == 2


# ---------------------------------------------------------------------------
# Test 2: parent never yields
# ---------------------------------------------------------------------------


async def test_parent_that_never_yields_is_woken_when_the_child_finishes(
    tmp_path: Path,
) -> None:
    manager = _SessionManager()
    runtime = _TaskRuntime()

    spawned = await _spawn(manager, runtime, "summarize the notes")
    child = spawned["session_key"]
    await manager.append_message(child, role="assistant", content="child result body")

    # No sessions_yield: the terminal announce alone must wake the parent.
    await announce_subagent_completion(
        _completion_event(child),
        session_manager=manager,
        task_runtime=runtime,
    )
    assert len(runtime.sent) == 1
    assert runtime.sent[0][0] == PARENT

    # The durable parent transcript append carries the child's result.
    parent_writes = [
        json.loads(content)
        for key, role, content, _provenance in manager.messages
        if key == PARENT and role == "system"
    ]
    assert any(
        payload.get("child_session_key") == child
        and "child result body" in json.dumps(payload.get("result"))
        for payload in parent_writes
    )

    # Re-announcing the same event must not double-deliver.
    await announce_subagent_completion(
        _completion_event(child),
        session_manager=manager,
        task_runtime=runtime,
    )
    assert len(runtime.sent) == 1

    # The terminal announce closes the settled group (see the comment in
    # ``announce_subagent_completion``), so a later turn with a new task id has
    # nothing to wait on. Yielding must return promptly with the documented
    # "continue the current turn" payload instead of hanging on a stale group.
    next_turn_ctx = ToolContext(
        is_owner=True,
        caller_kind=CallerKind.AGENT,
        session_key=PARENT,
        agent_id="main",
        task_id="task-next",
        run_mode="full",
    )
    token = current_tool_context.set(next_turn_ctx)
    try:
        next_turn_payload = json.loads(await sessions_tool.sessions_yield())
    finally:
        current_tool_context.reset(token)

    assert next_turn_payload["status"] == "no_pending_subagents"
    assert next_turn_payload["waited"] is False
    assert subagent_announce_module.open_subagent_spawn_groups(PARENT) == []

    # Yielding under the task that did spawn the (now settled) group still
    # reports a clean yield: the group close is idempotent and cannot deliver a
    # second parent wake.
    settled_ctx = ToolContext(
        is_owner=True,
        caller_kind=CallerKind.AGENT,
        session_key=PARENT,
        agent_id="main",
        task_id=PARENT_TASK,
        run_mode="full",
    )
    token = current_tool_context.set(settled_ctx)
    try:
        payload = json.loads(await sessions_tool.sessions_yield())
    finally:
        current_tool_context.reset(token)

    assert payload["status"] == "yielded"
    assert payload["waited"] is False
    assert len(runtime.sent) == 1
