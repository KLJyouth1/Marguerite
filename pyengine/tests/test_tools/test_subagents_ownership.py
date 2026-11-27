from __future__ import annotations

import json

import pytest
import structlog.testing

from opensquilla.tools.builtin import agents as agents_tool
from opensquilla.tools.builtin import sessions as sessions_tool
from opensquilla.tools.policy_runtime import (
    ToolSurfaceCapabilities,
    resolve_runtime_tool_surface,
)
from opensquilla.tools.registry import get_default_registry
from opensquilla.tools.types import (
    CallerKind,
    InteractionMode,
    ToolContext,
    ToolError,
    current_tool_context,
)
from opensquilla.tools.visibility import effective_tool_context


class _StubSessionManager:
    def __init__(self) -> None:
        self.killed: list[str] = []
        self.injected: list[tuple[str, str]] = []
        self.get_session_calls: list[str] = []

    async def get_current_session(self):
        return None

    async def list_sessions(self):
        return [
            {"session_key": "sub-legacy", "spawned_by": None, "status": "running"},
            {"session_key": "sub-owned", "spawned_by": "agent:main:parent", "status": "running"},
        ]

    async def get_session(self, session_key: str):
        self.get_session_calls.append(session_key)
        return {"session_key": session_key, "spawned_by": None, "status": "running"}

    async def kill_session(self, session_key: str) -> None:
        self.killed.append(session_key)

    async def inject_message(self, session_key: str, message: str, provenance: str) -> None:
        self.injected.append((session_key, message))


def _ctx(session_key: str | None) -> ToolContext:
    return ToolContext(
        is_owner=True,
        caller_kind=CallerKind.AGENT,
        session_key=session_key,
        agent_id="main",
    )


@pytest.fixture
def stub_manager():
    mgr = _StubSessionManager()
    sessions_tool.set_session_manager(mgr)
    sessions_tool.set_task_runtime(None)
    yield mgr
    sessions_tool.set_session_manager(None)
    sessions_tool.set_task_runtime(None)


@pytest.mark.asyncio
async def test_subagents_list_without_session_context_returns_empty_with_warning(
    stub_manager: _StubSessionManager,
) -> None:
    token = current_tool_context.set(_ctx(None))
    try:
        with structlog.testing.capture_logs() as captured:
            payload = json.loads(await agents_tool.subagents("list"))
    finally:
        current_tool_context.reset(token)

    assert payload == {"action": "list", "subagents": []}
    assert any(event["event"] == "subagents.list_no_session_context" for event in captured)


@pytest.mark.asyncio
@pytest.mark.parametrize("action", ["kill", "steer"])
async def test_subagents_mutating_action_without_session_context_raises(
    action: str,
    stub_manager: _StubSessionManager,
) -> None:
    token = current_tool_context.set(_ctx(None))
    kwargs = {"message": "new task"} if action == "steer" else {}
    try:
        with pytest.raises(ToolError, match="session context required"):
            await agents_tool.subagents(action, session_key="sub-legacy", **kwargs)
    finally:
        current_tool_context.reset(token)

    assert stub_manager.killed == []
    assert stub_manager.injected == []
    assert stub_manager.get_session_calls == []


def _unattended_ctx(caller_kind: CallerKind, **overrides) -> ToolContext:
    return ToolContext(
        caller_kind=caller_kind,
        interaction_mode=InteractionMode.UNATTENDED,
        session_key="cron:job-1" if caller_kind is CallerKind.CRON else "subagent:child",
        agent_id="main",
        **overrides,
    )


def test_subagents_is_hidden_for_cron_and_subagent_callers() -> None:

    registry = get_default_registry()
    caps = ToolSurfaceCapabilities(session_manager=True, task_runtime=True)
    cases = {
        "cron": effective_tool_context(
            session_key="cron:job-1",
            caller_kind=CallerKind.CRON,
            interaction_mode=InteractionMode.UNATTENDED,
            tool_surface_capabilities=caps,
            is_owner=False,
        ),
        "subagent": effective_tool_context(
            session_key="subagent:child",
            caller_kind=CallerKind.SUBAGENT,
            interaction_mode=InteractionMode.UNATTENDED,
            tool_surface_capabilities=caps,
        ),
        "channel-member": resolve_runtime_tool_surface(
            ToolContext(
                caller_kind=CallerKind.CHANNEL,
                interaction_mode=InteractionMode.UNATTENDED,
                session_key="telegram:member",
            ),
            capabilities=caps,
        ),
    }
    for label, ctx in cases.items():
        names = {d.name for d in registry.to_tool_definitions(ctx)}
        assert "subagents" not in names, label
        assert "agents_list" not in names, label


@pytest.mark.asyncio
@pytest.mark.parametrize("caller_kind", [CallerKind.CRON, CallerKind.SUBAGENT])
async def test_subagents_handler_rejects_unattended_callers_with_readable_reason(
    caller_kind: CallerKind,
    stub_manager: _StubSessionManager,
) -> None:
    token = current_tool_context.set(_unattended_ctx(caller_kind))
    try:
        with pytest.raises(ToolError) as excinfo:
            await agents_tool.subagents("list")
    finally:
        current_tool_context.reset(token)

    message = str(excinfo.value)
    assert "operator-only" in message
    assert "cron jobs" in message and "subagents" in message and "channel callers" in message
    # The denial must happen before any session mutation or lookup.
    assert stub_manager.killed == []
    assert stub_manager.get_session_calls == []


class _ParentedManager(_StubSessionManager):
    """Manager whose child session is owned by ``agent:main:parent``."""

    async def get_session(self, session_key: str):
        self.get_session_calls.append(session_key)
        return {
            "session_key": session_key,
            "spawned_by": "agent:main:parent",
            "status": "running",
        }


@pytest.fixture
def parented_manager():
    mgr = _ParentedManager()
    sessions_tool.set_session_manager(mgr)
    sessions_tool.set_task_runtime(None)
    yield mgr
    sessions_tool.set_session_manager(None)
    sessions_tool.set_task_runtime(None)


@pytest.mark.asyncio
async def test_subagents_kill_terminates_owned_child(
    parented_manager: _ParentedManager,
) -> None:
    token = current_tool_context.set(_ctx("agent:main:parent"))
    try:
        payload = json.loads(await agents_tool.subagents("kill", session_key="sub-1"))
    finally:
        current_tool_context.reset(token)

    assert payload == {"action": "kill", "session_key": "sub-1", "status": "killed"}
    assert parented_manager.killed == ["sub-1"]


@pytest.mark.asyncio
async def test_subagents_steer_delivers_instruction(
    parented_manager: _ParentedManager,
) -> None:
    token = current_tool_context.set(_ctx("agent:main:parent"))
    try:
        payload = json.loads(
            await agents_tool.subagents("steer", session_key="sub-1", message="switch to plan B")
        )
    finally:
        current_tool_context.reset(token)

    assert payload == {
        "action": "steer",
        "session_key": "sub-1",
        "status": "delivered",
    }
    assert parented_manager.injected == [("sub-1", "switch to plan B")]


@pytest.mark.asyncio
async def test_subagents_steer_rejects_child_owned_by_another_session(
    parented_manager: _ParentedManager,
) -> None:
    token = current_tool_context.set(_ctx("agent:main:other"))
    try:
        with pytest.raises(ToolError, match="was not spawned by this session"):
            await agents_tool.subagents("steer", session_key="sub-1", message="hi")
    finally:
        current_tool_context.reset(token)

    assert parented_manager.injected == []

