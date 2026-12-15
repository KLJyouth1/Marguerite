"""Small asyncio helpers for test-friendly background task spawning."""

from __future__ import annotations

import asyncio
import functools
import logging
import sys
from collections.abc import Coroutine
from typing import Any

log = logging.getLogger(__name__)

_WINDOWS_PROACTOR_PATCH_INSTALLED = False

_PROACTOR_CALLBACK_PATTERNS = (
    "_ProactorBasePipeTransport._call_connection_lost",
    "_ProactorBasePipeTransport._call_connection_made",
)


def _is_benign_proactor_error(context: dict[str, Any]) -> bool:
    message = str(context.get("message", ""))
    exception = context.get("exception")
    if not isinstance(exception, ConnectionResetError):
        return False
    return any(pat in message for pat in _PROACTOR_CALLBACK_PATTERNS)


def install_windows_proactor_patch() -> None:
    """Suppress benign ConnectionResetError from Windows ProactorEventLoop callbacks.

    Python's asyncio on Windows uses ProactorEventLoop which raises
    ``ConnectionResetError`` inside ``_call_connection_lost`` when the remote
    host has already force-closed the socket.  The connection is already gone
    so the error is meaningless — but asyncio logs it at ERROR level and
    pollutes the operator's log stream.

    Installs a custom event loop policy so that every new loop automatically
    downgrades those specific errors to DEBUG.  Safe to call multiple times.
    """
    global _WINDOWS_PROACTOR_PATCH_INSTALLED
    if _WINDOWS_PROACTOR_PATCH_INSTALLED:
        return
    if sys.platform != "win32":
        return

    _install_proactor_exception_handler()
    _WINDOWS_PROACTOR_PATCH_INSTALLED = True


def _install_proactor_exception_handler() -> None:
    """Monkey-patch ProactorBasePipeTransport to suppress the noisy error."""
    try:
        from asyncio.proactor_events import ProactorBasePipeTransport
    except ImportError:
        return

    original_call_connection_lost = ProactorBasePipeTransport._call_connection_lost

    @functools.wraps(original_call_connection_lost)
    def _patched_call_connection_lost(self: Any, exc: BaseException | None) -> None:
        try:
            original_call_connection_lost(self, exc)
        except ConnectionResetError:
            pass

    ProactorBasePipeTransport._call_connection_lost = _patched_call_connection_lost


# Strong references to every task spawned by ``create_background_task``.
# asyncio only keeps a weak reference to running tasks, so a caller that
# discards the returned task (e.g. gateway/boot.py) leaves it collectable —
# it can be cancelled by the garbage collector at any moment. Holding the
# tasks here keeps them alive until they finish, at which point the done
# callback drops them again so the set cannot grow without bound.
_BACKGROUND_TASKS: set[asyncio.Task[Any]] = set()


def _on_background_task_done(task: asyncio.Task[Any]) -> None:
    _BACKGROUND_TASKS.discard(task)
    if task.cancelled():
        return
    exc = task.exception()
    if exc is not None:
        # Retrieving the exception here also marks it consumed, so a failing
        # background task can never fail silently.
        log.error("asyncio.background_task_failed", exc_info=exc)


def create_background_task(coro: Coroutine[Any, Any, Any]) -> Any:
    """Create a background task and close unconsumed coroutines in tests.

    The task is registered in a module-level set so it stays strongly
    referenced (and therefore alive) even when the caller drops the return
    value, and its exception is logged by a done callback instead of being
    swallowed.
    """
    try:
        task = asyncio.create_task(coro)
    except Exception:
        frame = getattr(coro, "cr_frame", None)
        if frame is not None:
            coro.close()
        raise
    frame = getattr(coro, "cr_frame", None)
    if frame is not None and not isinstance(task, asyncio.Task):
        coro.close()
    if isinstance(task, asyncio.Task):
        _BACKGROUND_TASKS.add(task)
        task.add_done_callback(_on_background_task_done)
    return task


async def shutdown_background_tasks() -> None:
    """Cancel and await every pending task registered by create_background_task.

    Called on gateway shutdown so registered tasks have an explicit teardown
    path instead of being left as orphans.
    """
    loop = asyncio.get_running_loop()
    pending = [
        task
        for task in _BACKGROUND_TASKS
        if not task.done() and task.get_loop() is loop
    ]
    for task in pending:
        task.cancel()
    if pending:
        await asyncio.gather(*pending, return_exceptions=True)
    for task in list(_BACKGROUND_TASKS):
        if task.done():
            _BACKGROUND_TASKS.discard(task)
