"""Process-wide per-path write leases for concurrent tool execution.

Two agents writing the same file at the same time lose edits silently: both
read the old bytes, both write, the last writer wins. The fresh-read guard in
``write_tracking`` catches the sequential case, but not the interleaved one
where both reads happen before either write.

This module serialises mutating file tools per resolved path inside one
process. It is deliberately small:

* one ``asyncio.Lock`` per normalised absolute path;
* the holder is labelled with ``session_key:task_id`` so the waiter gets an
  actionable error instead of a bare timeout;
* a bounded wait (default 30s) instead of an unbounded hang.

Scope note: the lease is in-process. Cross-process coordination (several
sidecar processes on the same workspace) still relies on the fresh-read guard.
"""

from __future__ import annotations

import asyncio
import contextlib
import os
from pathlib import Path
from typing import AsyncIterator

from opensquilla.tools.types import SafeToolError, current_tool_context

DEFAULT_LEASE_TIMEOUT_SECONDS = 30.0

_locks: dict[str, asyncio.Lock] = {}
_holders: dict[str, str] = {}


def _resolve(path: str) -> str:
    ctx = current_tool_context.get()
    candidate = Path(path).expanduser()
    if not candidate.is_absolute():
        workspace = getattr(ctx, "workspace_dir", None) if ctx is not None else None
        if workspace:
            candidate = Path(workspace).expanduser() / candidate
    try:
        resolved = candidate.resolve(strict=False)
    except OSError:
        resolved = candidate.absolute()
    return os.path.normcase(str(resolved))


def _owner_label() -> str:
    ctx = current_tool_context.get()
    if ctx is None:
        return "unknown session"
    session_key = getattr(ctx, "session_key", None) or "unknown session"
    task_id = getattr(ctx, "task_id", None) or ""
    return f"{session_key}:{task_id}" if task_id else str(session_key)


@contextlib.asynccontextmanager
async def path_write_lease(
    path: str,
    *,
    timeout_seconds: float | None = None,
) -> AsyncIterator[None]:
    """Hold the write lease for ``path``; raise a readable error on timeout."""

    key = _resolve(path)
    lock = _locks.setdefault(key, asyncio.Lock())
    timeout = DEFAULT_LEASE_TIMEOUT_SECONDS if timeout_seconds is None else timeout_seconds
    owner = _owner_label()
    try:
        await asyncio.wait_for(lock.acquire(), timeout)
    except asyncio.TimeoutError:
        holder = _holders.get(key, "another session")
        # SafeToolError, not ToolError: the dispatcher only forwards authored
        # text to the model for SafeToolUserMessage subclasses. A bare ToolError
        # would reach the caller as "failed with an internal error", which is
        # exactly the unreadable rejection this lease exists to avoid.
        raise SafeToolError(
            f"{path} is being edited by {holder}. Wait for that write to finish, "
            "or work on a different file."
        ) from None
    _holders[key] = owner
    try:
        yield
    finally:
        _holders.pop(key, None)
        lock.release()


def reset_path_leases() -> None:
    """Drop all lease bookkeeping (tests and session teardown)."""
    _locks.clear()
    _holders.clear()
