"""PY-RT-02 regression: background tasks must be strongly held and loud.

``create_background_task`` used to only ``return task``.  Callers such as
``gateway/boot.py`` discard the return value, so the only reference left was
asyncio's weak one — the task could be garbage-collected (cancelled) at any
moment, and a failing task's exception was never retrieved nor logged.
"""

from __future__ import annotations

import asyncio
import gc
import logging

import pytest

from opensquilla import asyncio_utils
from opensquilla.asyncio_utils import create_background_task, shutdown_background_tasks

LOGGER_NAME = "opensquilla.asyncio_utils"


@pytest.fixture(autouse=True)
def _drain_registry() -> None:
    asyncio_utils._BACKGROUND_TASKS.clear()
    yield
    asyncio_utils._BACKGROUND_TASKS.clear()


async def _raise_boom() -> None:
    raise RuntimeError("boom-from-background-task")


async def _sleep_forever() -> None:
    await asyncio.sleep(3600)


async def test_failing_background_task_is_logged_not_swallowed(
    caplog: pytest.LogCaptureFixture,
) -> None:
    caplog.set_level(logging.ERROR, logger=LOGGER_NAME)

    # Deliberately drop the returned reference, exactly like boot.py does.
    create_background_task(_raise_boom())
    for _ in range(5):
        await asyncio.sleep(0)

    errors = [
        r for r in caplog.records if r.levelno >= logging.ERROR and r.name == LOGGER_NAME
    ]
    assert errors, "failing background task produced no ERROR log (silent failure)"
    assert any(
        r.exc_info is not None and "boom-from-background-task" in str(r.exc_info[1])
        for r in errors
    ), f"ERROR log did not carry the task exception: {errors!r}"


async def test_registry_keeps_strong_reference_after_caller_drops_it() -> None:
    task = create_background_task(_sleep_forever())
    assert task in asyncio_utils._BACKGROUND_TASKS

    del task
    gc.collect()
    await asyncio.sleep(0)

    pending = [t for t in asyncio_utils._BACKGROUND_TASKS if not t.done()]
    assert pending, "task was garbage-collected / cancelled once the caller dropped it"
    assert not pending[0].cancelled()

    await shutdown_background_tasks()


async def test_shutdown_background_tasks_cancels_and_awaits_pending() -> None:
    task = create_background_task(_sleep_forever())

    await shutdown_background_tasks()

    assert task.done()
    assert task.cancelled()
    assert not [t for t in asyncio_utils._BACKGROUND_TASKS if not t.done()]
